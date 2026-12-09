//! The sheet broker: questions for the vault's own sheets
//! app (a small Quickshell process the service starts, port `SheetsApp`).
//! A sheet goes to every connected sheets client (`hello` "sheets"); the
//! first answer counts, the others get `sheet_gone`. No sheets client:
//! the app is started and given a few seconds to connect. The unlock sheet
//! (VK1) runs here: the shell asks with `unlock_ask` and never sees the
//! password.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;
use std::time::Duration;

use anyhow::anyhow;
use spectra_rt::sync::oneshot;
use spectra_vault_core::protocol::{Method, ServerMsg};
use spectra_vault_core::sheet::{Answer, Sheet};

use super::core::Core;
use crate::secret::Secret;
use crate::vault::provider::Proof;

/// How long the app gets to connect after a start.
pub const CONNECT: Duration = Duration::from_secs(8);
/// How long a sheet waits for the user.
pub const WAIT: Duration = Duration::from_secs(120);
/// How often the app's start is asked again while none connects.
const RESTART: Duration = Duration::from_millis(250);

/// The sheets waiting for an answer, and the ids taken down already: a
/// sheet taken down before it went out (its ask still waiting for the app
/// to connect) is never sent, so none stays up with nobody owning it.
#[derive(Default)]
pub struct Waits {
    /// Each with the sheet as last sent (a new app gets it again).
    open: HashMap<u64, (oneshot::Sender<Answer>, Sheet)>,
    done: VecDeque<u64>,
}

/// Taken-down ids kept (the newest).
const DONE_KEPT: usize = 64;

impl Waits {
    pub fn remove(&mut self, id: &u64) -> Option<oneshot::Sender<Answer>> {
        self.open.remove(id).map(|(tx, _)| tx)
    }

    fn done(&mut self, id: u64) {
        self.open.remove(&id);
        if !self.done.contains(&id) {
            if self.done.len() >= DONE_KEPT {
                self.done.pop_front();
            }
            self.done.push_back(id);
        }
    }
}

/// Starts the sheets app (detached; it connects back as client "sheets").
pub trait SheetsApp: Send + Sync {
    fn start(&self) -> anyhow::Result<()>;
}

/// No app (tests, or a build without one): sheets wait for a client that
/// may connect by itself.
pub struct NoSheetsApp;
impl SheetsApp for NoSheetsApp {
    fn start(&self) -> anyhow::Result<()> {
        Err(anyhow!("no sheets app"))
    }
}

impl Core {
    /// Makes sure a sheets client listens; false when none came. The start
    /// is asked again every `RESTART`: one asked while the last app still
    /// quits (it quits right after a typed secret) is a no-op.
    async fn sheets_ready(&self, connect: Duration) -> bool {
        if self.sheets.receiver_count() > 0 {
            return true;
        }
        if let Err(e) = self.deps.sheets_app.start() {
            eprintln!("vault: sheets: {e:#}");
        }
        let until = std::time::Instant::now() + connect;
        let mut asked = std::time::Instant::now();
        while std::time::Instant::now() < until {
            spectra_rt::time::sleep(Duration::from_millis(50)).await;
            if self.sheets.receiver_count() > 0 {
                return true;
            }
            if asked.elapsed() >= RESTART {
                asked = std::time::Instant::now();
                let _ = self.deps.sheets_app.start();
            }
        }
        eprintln!("vault: sheets: the app did not connect");
        false
    }

    /// The sheets still waiting for an answer, as sent last: for a sheets
    /// client that just said hello (the app before it may have quit with
    /// them).
    pub fn open_sheets(&self) -> Vec<ServerMsg> {
        let w = self.sheet_waits.lock().unwrap();
        let mut open: Vec<_> = w
            .open
            .iter()
            .map(|(id, (_, sheet))| (*id, sheet.clone()))
            .collect();
        open.sort_by_key(|(id, _)| *id);
        open.into_iter()
            .map(|(id, sheet)| ServerMsg::Sheet { id, sheet })
            .collect()
    }

    /// A sheets client went away: with sheets still waiting and no other
    /// client, the app is started again to show them.
    pub async fn sheets_left(&self) {
        let waiting = !self.sheet_waits.lock().unwrap().open.is_empty();
        if waiting && self.sheets.receiver_count() == 0 {
            self.sheets_ready(CONNECT).await;
        }
    }

    /// A new sheet id.
    pub fn sheet_id(&self) -> u64 {
        self.next_ask.fetch_add(1, Ordering::Relaxed)
    }

    /// Shows `sheet` as `id` (again, e.g. with an error) and waits for
    /// its answer; `None`: no app, timed out or the app went away. The
    /// sheet stays up until [`Core::sheet_done`].
    pub async fn ask_sheet(&self, id: u64, sheet: Sheet, wait: Duration) -> Option<Answer> {
        let rx = self.post_sheet(id, sheet).await?;
        let r = spectra_rt::time::timeout(wait, rx).await;
        self.sheet_waits.lock().unwrap().remove(&id);
        r.ok().and_then(Result::ok)
    }

    /// Shows `sheet` as `id` and gives the receiver of its answer (None:
    /// no sheets app, or taken down already). The caller removes the wait.
    pub async fn post_sheet(&self, id: u64, sheet: Sheet) -> Option<oneshot::Receiver<Answer>> {
        if !self.sheets_ready(CONNECT).await {
            return None;
        }
        let (tx, rx) = oneshot::channel();
        let mut w = self.sheet_waits.lock().unwrap();
        if w.done.contains(&id) {
            return None;
        }
        w.open.insert(id, (tx, sheet.clone()));
        // Under the lock: a `sheet_done` can only come after it.
        let _ = self.sheets.send(ServerMsg::Sheet { id, sheet });
        Some(rx)
    }

    /// A waiting sheet shown again with new contents (the finger's state);
    /// nothing once it was answered or taken down.
    pub fn sheet_update(&self, id: u64, sheet: Sheet) {
        let mut w = self.sheet_waits.lock().unwrap();
        if let Some(open) = w.open.get_mut(&id) {
            open.1 = sheet.clone();
            let _ = self.sheets.send(ServerMsg::Sheet { id, sheet });
        }
    }

    /// Takes the sheet down everywhere, also one still on its way.
    pub fn sheet_done(&self, id: u64) {
        let mut w = self.sheet_waits.lock().unwrap();
        w.done(id);
        let _ = self.sheets.send(ServerMsg::SheetGone { id });
    }

    /// One question, asked once, then taken down.
    pub async fn ask_once(&self, sheet: Sheet, wait: Duration) -> Option<Answer> {
        let id = self.sheet_id();
        let a = self.ask_sheet(id, sheet, wait).await;
        self.sheet_done(id);
        a
    }

    /// An answer from the sheets app.
    pub fn sheet_answer(&self, id: u64, a: Answer) {
        if let Some(tx) = self.sheet_waits.lock().unwrap().remove(&id) {
            let _ = tx.send(a);
        }
    }

    /// For passkeys and the like: the account must be open; asks with the
    /// unlock sheet when it is not.
    pub async fn ensure_open(&self, account: &str, reason: &str) -> anyhow::Result<()> {
        if self.vault.lock().unwrap().is_open(account) {
            return Ok(());
        }
        self.unlock_with_sheet(Some(account), reason).await
    }

    /// Checks a typed secret against an open account without changing
    /// anything (passkeys with `verify = "always"`).
    pub async fn verify_secret(&self, account: &str, secret: Secret, method: Method) -> bool {
        if method == Method::Fingerprint {
            return false;
        }
        let Some(rec) = self.vault.lock().unwrap().record(account) else {
            return false;
        };
        let provider = self.deps.provider.clone();
        let hash = super::core::secret_hash(&secret);
        let ok = spectra_rt::spawn_blocking(move || {
            let proof = match method {
                Method::Password => Proof::Password(&secret),
                Method::Pin | Method::Fingerprint => Proof::Pin(&secret),
            };
            provider.unlock(&rec, proof).is_ok()
        })
        .await
        .unwrap_or(false);
        if ok {
            self.remember_secret(account, hash);
        }
        ok
    }
}
