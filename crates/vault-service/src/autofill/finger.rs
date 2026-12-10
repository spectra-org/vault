//! The bubble's inline unlock with the finger (FV2, decision 171): while
//! the bubble asks for an unlock and a key is held for that account, the
//! service runs the reader beside it (only while the bubble shows: a hidden
//! bubble ends the run and releases the reader). A match opens the
//! account from the held key and the bubble shows its logins; the bubble
//! only shows the state.

use std::sync::Arc;

use spectra_vault_core::sheet::{Answer, Finger, FingerState, Sheet};

use super::bubble::{Next, Target};
use super::sheet::View;
use crate::fingerprint::flow::{Run, Waited};
use crate::service::Core;
use crate::service::sheets::WAIT;

/// How the bubble's wait ended.
pub(super) enum Got {
    Answer(Answer),
    /// The reader matched for this account.
    Matched(String),
    /// No answer: timed out, hidden, or the sheets app went away.
    None,
}

/// The run a bubble keeps across its redraws: for one account.
#[derive(Default)]
pub(super) struct BubbleRun(Option<(String, Run)>);

impl Core {
    /// Shows bubble `id` as `sheet` and waits for its answer, the reader
    /// running beside it while it offers the finger.
    pub(super) async fn autofill_wait(&self, id: u64, sheet: &Sheet, run: &mut BubbleRun) -> Got {
        let (account, mut finger) = match sheet {
            Sheet::Autofill { locked, finger, .. } if !locked.is_empty() => {
                (locked.clone(), finger.as_deref().cloned())
            }
            _ => (String::new(), None),
        };
        let listens = matches!(&finger, Some(f) if f.state == FingerState::Waiting);
        if !listens {
            run.0 = None;
        } else if run.0.as_ref().is_none_or(|(a, _)| *a != account) {
            run.0 = Some((account.clone(), Run::start(&self.deps.reader)));
        }
        let Some(mut rx) = self.post_sheet(id, sheet.clone()).await else {
            return Got::None;
        };
        let mut r = run.0.take().map(|(_, r)| r);
        let show = |f: &Option<Finger>| {
            let mut s = sheet.clone();
            if let Sheet::Autofill { finger, .. } = &mut s {
                *finger = f.clone().map(Box::new);
            }
            s
        };
        let accounts = [account.clone()];
        let w = self
            .wait_with_finger(id, &mut rx, &mut r, &accounts, &mut finger, &show, WAIT)
            .await;
        run.0 = r.map(|r| (account.clone(), r));
        match w {
            Waited::Answer(a) => Got::Answer(a),
            Waited::Matched => Got::Matched(account),
            Waited::None => Got::None,
        }
    }

    /// The reader matched: opens `account` from its held key, then the
    /// bubble shows the logins (or the unlock again if that failed).
    pub(super) async fn autofill_finger(self: &Arc<Self>, t: &Target, account: &str) -> Next {
        // Not redrawn by the unlock's own recheck (`autofill_recheck`).
        self.autofill.lock().unwrap().unlocking = true;
        let r = self.unlock_held(account).await;
        self.autofill.lock().unwrap().unlocking = false;
        match r {
            Ok(()) => {
                let me = self.clone();
                let name = account.to_string();
                spectra_rt::spawn(async move { me.sync(&name).await });
                self.autofill_again(t, View::Logins, String::new())
            }
            Err(e) => {
                eprintln!("vault: {account}: no fingerprint unlock ({e:#})");
                self.finger_forget(Some(account), crate::fingerprint::Why::Expired);
                self.autofill_again(t, View::Unlock(account.into()), String::new())
            }
        }
    }
}
