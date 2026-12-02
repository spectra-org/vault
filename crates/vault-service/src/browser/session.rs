//! The live browser sessions: one per connected `spectra-browser-host`
//! (one per running browser), keyed by the browser's pid, with the login
//! field that has the focus in it now and the fills waiting for an answer.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use spectra_rt::sync::{oneshot, watch};
use spectra_vault_core::browser::{FieldRef, FieldReport, web_origin};
use spectra_vault_core::protocol::{ClientMsg, ServerMsg};

use crate::service::core::Reply;

pub struct Session {
    pub pid: u32,
    pub tx: Reply,
    /// The login field focused in this browser now, and since when.
    pub focus: Option<(FieldReport, Instant)>,
}

#[derive(Default)]
struct Inner {
    next: u64,
    sessions: HashMap<u64, Session>,
    waits: HashMap<u64, oneshot::Sender<Result<(), String>>>,
}

/// What the extension says about the focused window's browser.
#[derive(Clone, Debug, PartialEq)]
pub enum Sensed {
    /// No extension there: AT-SPI's word stands.
    None,
    /// The extension is there and no login field has the focus.
    Nothing,
    /// This login field has the focus (session id, report).
    Field(u64, FieldReport),
}

pub struct Browsers {
    inner: Mutex<Inner>,
    /// Bumped on every focus report.
    seen: watch::Sender<u64>,
    /// "Never for this site".
    pub never: super::never::Never,
    /// The last sign-in offered (a hash of host, user name and password):
    /// a page's submit and its button click are one sign-in.
    recent: Mutex<Option<([u8; 32], Instant)>>,
}

/// One sign-in caught twice within this is offered once.
const SAME_SIGN_IN: Duration = Duration::from_secs(10);

impl Default for Browsers {
    fn default() -> Self {
        Self {
            inner: Mutex::default(),
            seen: watch::channel(0).0,
            never: Default::default(),
            recent: Mutex::default(),
        }
    }
}

impl Browsers {
    /// False when this sign-in was just offered.
    pub fn fresh(&self, host: &str, username: &str, password: &crate::secret::Secret) -> bool {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        for part in [
            host.as_bytes(),
            b"\0",
            username.as_bytes(),
            b"\0",
            password.bytes(),
        ] {
            h.update(part);
        }
        let key: [u8; 32] = h.finalize().into();
        let mut r = self.recent.lock().unwrap();
        if r.as_ref()
            .is_some_and(|(k, at)| *k == key && at.elapsed() < SAME_SIGN_IN)
        {
            return false;
        }
        *r = Some((key, Instant::now()));
        true
    }

    pub fn open(&self, pid: u32, tx: Reply) -> u64 {
        let mut i = self.inner.lock().unwrap();
        i.next += 1;
        let id = i.next;
        i.sessions.insert(
            id,
            Session {
                pid,
                tx,
                focus: None,
            },
        );
        id
    }

    pub fn close(&self, id: u64) {
        self.inner.lock().unwrap().sessions.remove(&id);
        self.seen.send_modify(|n| *n += 1);
    }

    /// The newest session of the browser with process id `pid`.
    pub fn of(&self, pid: u32) -> Option<u64> {
        let i = self.inner.lock().unwrap();
        i.sessions
            .iter()
            .filter(|(_, s)| s.pid == pid && pid > 0)
            .map(|(id, _)| *id)
            .max()
    }

    pub fn pid(&self, id: u64) -> Option<u32> {
        self.inner.lock().unwrap().sessions.get(&id).map(|s| s.pid)
    }

    /// The focus messages; false: not one of them (the caller handles it).
    pub fn note(&self, id: u64, m: &ClientMsg) -> bool {
        let mut i = self.inner.lock().unwrap();
        match m {
            ClientMsg::BrowserFocus { field } => {
                if let Some(s) = i.sessions.get_mut(&id) {
                    s.focus = web_origin(&field.origin).then(|| (field.clone(), Instant::now()));
                }
            }
            ClientMsg::BrowserBlur { at } => {
                if let Some(s) = i.sessions.get_mut(&id)
                    && s.focus.as_ref().is_some_and(|(f, _)| f.at == *at)
                {
                    s.focus = None;
                }
            }
            ClientMsg::BrowserFilled { req, ok, error } => {
                if let Some(w) = i.waits.remove(req) {
                    let _ = w.send(if *ok { Ok(()) } else { Err(error.clone()) });
                }
                return true;
            }
            _ => return false,
        }
        drop(i);
        self.seen.send_modify(|n| *n += 1);
        true
    }

    fn now(&self, pid: u32, since: Option<Instant>) -> Option<Sensed> {
        let id = self.of(pid)?;
        let i = self.inner.lock().unwrap();
        Some(match &i.sessions.get(&id)?.focus {
            Some((f, at)) if since.is_none_or(|s| *at >= s) => Sensed::Field(id, f.clone()),
            _ => Sensed::Nothing,
        })
    }

    /// The focused login field of browser `pid`. The page's report and
    /// AT-SPI's focus event race: a report newer than `since` is waited
    /// for up to `wait`; then whatever it last said (still focused) holds.
    pub async fn sensed(&self, pid: u32, since: Instant, wait: Duration) -> Sensed {
        let mut seen = self.seen.subscribe();
        let until = spectra_rt::time::sleep(wait);
        let mut until = std::pin::pin!(until);
        loop {
            match self.now(pid, Some(since)) {
                None | Some(Sensed::None) => return Sensed::None,
                Some(s @ Sensed::Field(..)) => return s,
                Some(Sensed::Nothing) => {}
            }
            spectra_rt::select! {
                r = seen.changed() => if r.is_err() { break },
                () = &mut until => break,
            }
        }
        match self.now(pid, None) {
            None => Sensed::None,
            Some(s) => s,
        }
    }

    /// The login field focused now in browser `pid`, however old its report.
    pub fn reported(&self, pid: u32) -> Option<(u64, FieldReport)> {
        match self.now(pid, None)? {
            Sensed::Field(id, f) => Some((id, f)),
            _ => None,
        }
    }

    /// Changes at every focus report (and a closed session).
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.seen.subscribe()
    }

    /// Whether `at` is still the focused field of session `id`.
    pub fn still(&self, id: u64, at: &FieldRef) -> bool {
        let i = self.inner.lock().unwrap();
        i.sessions
            .get(&id)
            .and_then(|s| s.focus.as_ref())
            .is_some_and(|(f, _)| f.at == *at)
    }

    /// `still`, waiting up to `wait` for it: a bubble that took the
    /// keyboard blurred the page, which reports the field again once the
    /// keyboard is back.
    pub async fn refocused(&self, id: u64, at: &FieldRef, wait: Duration) -> bool {
        let mut seen = self.seen.subscribe();
        let until = spectra_rt::time::sleep(wait);
        let mut until = std::pin::pin!(until);
        loop {
            if self.still(id, at) {
                return true;
            }
            spectra_rt::select! {
                r = seen.changed() => if r.is_err() { return false },
                () = &mut until => return self.still(id, at),
            }
        }
    }

    /// Sends `msg` (built with the request id) to session `id`; the answer
    /// comes back through the returned receiver.
    pub fn ask(
        &self,
        id: u64,
        msg: impl FnOnce(u64) -> ServerMsg,
    ) -> Option<oneshot::Receiver<Result<(), String>>> {
        let mut i = self.inner.lock().unwrap();
        i.next += 1;
        let req = i.next;
        let tx = i.sessions.get(&id)?.tx.clone();
        let (wtx, wrx) = oneshot::channel();
        i.waits.insert(req, wtx);
        if tx.send(msg(req)).is_err() {
            i.waits.remove(&req);
            return None;
        }
        Some(wrx)
    }
}
