//! The finger on a sheet: a reader run beside the sheet's answer, each
//! event shown on the sheet (`Finger`), a match releasing the held key
//! (VK1) or verifying a passkey sign-in (PK1). Shared by both sheets.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use spectra_rt::JoinHandle;
use spectra_rt::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use spectra_rt::sync::oneshot;
use spectra_vault_core::sheet::{Answer, Finger, FingerState, Sheet};

use super::held::{Why, boot_s};
use super::reader::{Event, Reader};
use crate::service::Core;
use crate::service::core::blocking;
use crate::vault::provider::Proof;

/// One reader run; stopped (and the reader released) when dropped.
pub struct Run {
    handle: JoinHandle<()>,
    rx: UnboundedReceiver<Event>,
}

impl Run {
    pub fn start(reader: &Arc<dyn Reader>) -> Self {
        let (tx, rx) = unbounded_channel();
        let handle = spectra_rt::spawn(reader.verify(tx));
        Self { handle, rx }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

/// The next event of a run; never once there is none (or it ended).
async fn next(run: &mut Option<Run>) -> Event {
    if let Some(r) = run
        && let Some(e) = r.rx.recv().await
    {
        return e;
    }
    *run = None;
    std::future::pending().await
}

/// The finger on a passkey sheet (PK1, PN1 with `verify`): the accounts a
/// finger may verify (a key held: an interactive unlock came first), what
/// the sheet shows, the reader run and whether the service saw a match.
#[derive(Default)]
pub struct Verifier {
    pub accounts: Vec<String>,
    pub finger: Option<Finger>,
    pub run: Option<Run>,
    pub matched: bool,
}

impl Verifier {
    /// A "fingerprint" answer verifies `account` only after the service's
    /// own match, and only for an account it may verify.
    pub fn verifies(&self, account: &str) -> bool {
        self.matched && self.accounts.iter().any(|a| a == account)
    }

    /// The run ends (the reader released).
    pub fn stop(&mut self) {
        self.run = None;
    }
}

/// How a wait for a sheet's answer ended.
pub enum Waited {
    Answer(Answer),
    /// The reader matched (the run is over).
    Matched,
    /// No answer: timed out, or the sheets app went away.
    None,
}

/// What an event did to the finger's state.
enum Step {
    Show,
    /// Shown, and the run is over.
    Stop,
    Matched,
    /// The reader is not there after all: the finger leaves the sheet.
    Silent,
}

/// How long a look at the reader stands (a plugged-in reader shows within it).
const READER_LOOK: Duration = Duration::from_secs(30);

impl Core {
    /// Looks at the reader (read-only) unless it was looked at lately: while
    /// none is there with a finger of this user, no sheet offers or mentions a
    /// finger.
    pub async fn finger_reader_check(&self) {
        if !self.cfg().unlock.fingerprint.enable {
            return;
        }
        {
            let mut at = self.finger_reader_at.lock().unwrap();
            if at.is_some_and(|t| t.elapsed() < READER_LOOK) {
                return;
            }
            *at = Some(Instant::now());
        }
        let there = self.deps.reader.present().await;
        self.finger_reader.store(there, Ordering::SeqCst);
    }

    /// The finger an unlock sheet for `account` offers: None while
    /// fingerprint unlock is off; waiting while a key is held; else why
    /// an unlock is needed once.
    pub fn finger_offer(&self, account: &str) -> Option<Finger> {
        let cfg = self.cfg().unlock.fingerprint;
        if !cfg.enable || !self.finger_reader.load(Ordering::SeqCst) {
            return None;
        }
        let held = self.fingers.lock().unwrap();
        Some(if held.has(account) {
            Finger {
                state: FingerState::Waiting,
                tries_left: held.tries_left(account),
                ..Default::default()
            }
        } else {
            Finger {
                state: FingerState::NeedsUnlock,
                why: held.why(account).word().into(),
                max_age_h: cfg.max_age_h,
                ..Default::default()
            }
        })
    }

    /// Of `accounts`, those a finger may verify (a key held).
    pub fn finger_accounts(&self, accounts: &[String]) -> Vec<String> {
        if !self.cfg().unlock.fingerprint.enable {
            return Vec::new();
        }
        let held = self.fingers.lock().unwrap();
        let mut v: Vec<String> = accounts.iter().filter(|a| held.has(a)).cloned().collect();
        v.sort();
        v.dedup();
        v
    }

    /// The finger for a passkey sheet over `accounts` (none without
    /// `verify`, or with fingerprint unlock off, or no key held).
    pub fn finger_verifier(&self, accounts: &[String], verify: bool) -> Verifier {
        if !verify {
            return Verifier::default();
        }
        let accounts = self.finger_accounts(accounts);
        if accounts.is_empty() {
            return Verifier::default();
        }
        let tries_left = {
            let held = self.fingers.lock().unwrap();
            accounts
                .iter()
                .map(|a| held.tries_left(a))
                .min()
                .unwrap_or(0)
        };
        Verifier {
            finger: Some(Finger {
                state: FingerState::Waiting,
                tries_left,
                ..Default::default()
            }),
            run: Some(Run::start(&self.deps.reader)),
            accounts,
            matched: false,
        }
    }

    /// Counts one event against `accounts` and changes `f`.
    fn finger_event(&self, accounts: &[String], f: &mut Finger, ev: Event) -> Step {
        match ev {
            Event::Reading => f.state = FingerState::Reading,
            Event::Retry(h) => {
                f.state = FingerState::Retry;
                f.hint = h.into();
            }
            Event::NoMatch => {
                let mut held = self.fingers.lock().unwrap();
                let left = accounts.iter().map(|a| held.fail(a)).min().unwrap_or(0);
                if left == 0 {
                    eprintln!("vault: fingerprint off after {} tries", super::held::TRIES);
                    f.state = FingerState::Off;
                    f.tries_left = 0;
                    return Step::Stop;
                }
                f.state = FingerState::NoMatch;
                f.tries_left = left;
            }
            Event::Unavailable(h) => {
                if super::fprintd::absent(h) {
                    self.finger_reader.store(false, Ordering::SeqCst);
                    return Step::Silent;
                }
                f.state = FingerState::Unavailable;
                f.hint = h.into();
                return Step::Stop;
            }
            Event::Matched => {
                let mut held = self.fingers.lock().unwrap();
                for a in accounts {
                    held.matched(a);
                }
                f.state = FingerState::Matched;
                return Step::Matched;
            }
        }
        Step::Show
    }

    /// Waits for the answer to sheet `id` (`rx`) while `run` goes on: each
    /// event changes `finger` and the sheet is shown again (`show`).
    #[allow(clippy::too_many_arguments)]
    pub async fn wait_with_finger(
        &self,
        id: u64,
        rx: &mut oneshot::Receiver<Answer>,
        run: &mut Option<Run>,
        accounts: &[String],
        finger: &mut Option<Finger>,
        show: &(dyn Fn(&Option<Finger>) -> Sheet + Sync),
        wait: Duration,
    ) -> Waited {
        let until = std::time::Instant::now() + wait;
        loop {
            let left = until.saturating_duration_since(std::time::Instant::now());
            spectra_rt::select! {
                a = &mut *rx => {
                    return a.map_or(Waited::None, Waited::Answer);
                },
                ev = next(run) => {
                    let Some(f) = finger.as_mut() else { *run = None; continue };
                    match self.finger_event(accounts, f, ev) {
                        Step::Show => {}
                        Step::Stop => *run = None,
                        Step::Silent => {
                            *run = None;
                            *finger = None;
                        }
                        Step::Matched => {
                            *run = None;
                            return Waited::Matched;
                        }
                    }
                    self.sheet_update(id, show(finger));
                },
                () = spectra_rt::time::sleep(left) => {
                    self.sheet_waits.lock().unwrap().remove(&id);
                    return Waited::None;
                },
            }
        }
    }

    /// An interactive unlock of `account` went through: keep its key for a
    /// finger (only while fingerprint unlock is on).
    pub(crate) fn finger_arm(&self, account: &str, key: crate::secret::Secret) {
        self.fingers.lock().unwrap().arm(account, key, boot_s());
    }

    /// Drops held keys (one account's or all) and says so in the log.
    pub fn finger_forget(&self, account: Option<&str>, why: Why) {
        if self.fingers.lock().unwrap().forget(account, why) {
            eprintln!("vault: fingerprint keys forgotten ({})", why.word());
        }
    }

    /// Once a second: drops keys older than `max_age_h`.
    pub(crate) fn finger_tick(&self) {
        let h = u64::from(self.cfg().unlock.fingerprint.max_age_h);
        let gone = self.fingers.lock().unwrap().expire(boot_s(), h * 3600);
        if !gone.is_empty() {
            eprintln!("vault: fingerprint keys expired");
        }
    }

    /// Opens `account` from its held key (after a match).
    pub async fn unlock_held(&self, account: &str) -> anyhow::Result<()> {
        let key = self
            .fingers
            .lock()
            .unwrap()
            .key(account)
            .ok_or_else(|| anyhow!("no key held for {account}"))?;
        let rec = self
            .vault
            .lock()
            .unwrap()
            .record(account)
            .ok_or_else(|| anyhow!("no account {account}"))?;
        let provider = self.deps.provider.clone();
        let session = blocking(move || provider.unlock(&rec, Proof::UserKey(&key))).await??;
        self.vault.lock().unwrap().opened(account, session)?;
        self.touch();
        self.signed_in();
        eprintln!("vault: {account} unlocked (fingerprint)");
        self.publish();
        Ok(())
    }
}
