//! Asking the user for one passkey request (105 phase 3): one sheet id for
//! the whole request (shown again with an error after a wrong PIN), torn
//! down when the request ends, and cancelled when the host sends
//! CTAPHID_CANCEL (or resyncs the channel).

use std::sync::Arc;

use spectra_rt::sync::watch;
use spectra_vault_core::protocol::Method;
use spectra_vault_core::sheet::{Answer, Finger, Sheet};
use spectra_vault_fido::CtapError;

use crate::fingerprint::flow::{Verifier, Waited};
use crate::secret::Secret;
use crate::service::Core;
use crate::service::sheets::WAIT;

pub struct Ask {
    pub core: Arc<Core>,
    id: u64,
    cancel: watch::Receiver<bool>,
}

impl Ask {
    pub fn new(core: Arc<Core>, cancel: watch::Receiver<bool>) -> Self {
        let id = core.sheet_id();
        Self { core, id, cancel }
    }

    /// Resolves once the host cancels.
    async fn cancelled(&mut self) {
        while !*self.cancel.borrow() {
            if self.cancel.changed().await.is_err() {
                // The request's owner is gone: as good as cancelled.
                return;
            }
        }
    }

    /// Shows `sheet` and waits for the answer. Cancel: KEEPALIVE_CANCEL; no
    /// answer (no sheets app, timeout): OPERATION_DENIED. A declined sheet
    /// comes back as an answer with `ok` false.
    pub async fn sheet(&mut self, sheet: Sheet) -> Result<Answer, CtapError> {
        let core = self.core.clone();
        let id = self.id;
        spectra_rt::select! {
            a = core.ask_sheet(id, sheet, WAIT) => a.ok_or(CtapError::OperationDenied),
            () = self.cancelled() => Err(CtapError::KeepaliveCancel),
        }
    }

    /// `sheet` with the finger (PK1, PN1 with `verify`): shows
    /// `show(finger)` while the reader runs; a match is kept in `v` and
    /// shown, and the sheet answers with `method` "fingerprint".
    /// Cancellable like `sheet`.
    pub async fn sheet_finger(
        &mut self,
        show: &(dyn Fn(&Option<Finger>) -> Sheet + Sync),
        v: &mut Verifier,
    ) -> Result<Answer, CtapError> {
        let core = self.core.clone();
        let id = self.id;
        let mut rx = core
            .post_sheet(id, show(&v.finger))
            .await
            .ok_or(CtapError::OperationDenied)?;
        loop {
            spectra_rt::select! {
                w = core.wait_with_finger(id, &mut rx, &mut v.run, &v.accounts, &mut v.finger, show, WAIT) => match w {
                    Waited::Answer(a) => return Ok(a),
                    Waited::None => return Err(CtapError::OperationDenied),
                    Waited::Matched => {
                        v.matched = true;
                        core.sheet_update(id, show(&v.finger));
                    }
                },
                () = self.cancelled() => return Err(CtapError::KeepaliveCancel),
            }
        }
    }

    /// The unlock sheet for `account`, cancellable like `sheet`.
    pub async fn unlock(&mut self, account: &str, reason: &str) -> Result<(), CtapError> {
        let core = self.core.clone();
        spectra_rt::select! {
            r = core.ensure_open(account, reason) => r.map_err(|e| {
                eprintln!("vault: passkeys: {account} stayed locked ({e:#})");
                CtapError::OperationDenied
            }),
            () = self.cancelled() => Err(CtapError::KeepaliveCancel),
        }
    }

    /// The unlock sheet for `account` without the finger (TW1: the typed
    /// secret is what the security key's PIN is compared with).
    pub async fn unlock_typed(&mut self, account: &str, reason: &str) -> Result<(), CtapError> {
        let core = self.core.clone();
        spectra_rt::select! {
            r = core.unlock_with_sheet_typed(account, reason) => r.map_err(|e| {
                eprintln!("vault: passkeys: {account} stayed locked ({e:#})");
                CtapError::OperationDenied
            }),
            () = self.cancelled() => Err(CtapError::KeepaliveCancel),
        }
    }

    /// `verify = "always"`: the answer verifies `account` (a typed secret
    /// that opens it, or a finger the service itself saw match); else the
    /// sheet's error.
    pub async fn checked(&self, v: &Verifier, account: &str, a: &Answer) -> Result<(), String> {
        if a.method == Method::Fingerprint {
            return if v.verifies(account) {
                Ok(())
            } else {
                Err(format!("use the PIN or password for {account}"))
            };
        }
        if self.verified(account, a).await {
            Ok(())
        } else {
            Err("wrong PIN or password".into())
        }
    }

    /// `verify = "always"`: the typed PIN or password must open `account`.
    pub async fn verified(&self, account: &str, a: &Answer) -> bool {
        let method: Method = a.method;
        let secret = Secret::text(a.secret.clone());
        !secret.is_empty() && self.core.verify_secret(account, secret, method).await
    }
}

impl Drop for Ask {
    fn drop(&mut self) {
        self.core.sheet_waits.lock().unwrap().remove(&self.id);
        self.core.sheet_done(self.id);
    }
}
