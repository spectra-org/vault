//! VK1, the unlock sheet, with the finger (FV2, decision 171): asks for
//! the master password or PIN in the sheets app until the account opens,
//! the user cancels, or `TRIES` wrong answers. With fingerprint unlock on
//! and a key held for the account, the service runs the reader beside it:
//! a match opens the account from the held key; the sheet only shows the
//! state. Without a held key it says the master password or PIN is needed
//! once.

use std::time::Duration;

use anyhow::anyhow;
use spectra_vault_core::model::Status;
use spectra_vault_core::protocol::Method;
use spectra_vault_core::sheet::{Finger, FingerState, Sheet};

use super::core::Core;
use super::sheets::WAIT;
use crate::fingerprint::flow::{Run, Waited};
use crate::secret::Secret;

/// Unlock tries per sheet.
const TRIES: usize = 5;
/// How long "Unlocked" stays on the sheet after a finger.
const MATCHED_MS: u64 = 300;

impl Core {
    /// The account an unlock sheet is for: `account`, else the first
    /// locked one.
    fn locked_account(&self, account: Option<&str>) -> anyhow::Result<String> {
        let accounts = self.state.borrow().accounts.clone();
        let a = match account {
            Some(n) => accounts.iter().find(|a| a.name == n),
            // Signed in: one that needs a sign-in first opens in the accounts page.
            None => accounts
                .iter()
                .find(|a| a.status == Status::Locked && a.login == "ok"),
        };
        a.map(|a| a.name.clone())
            .ok_or_else(|| anyhow!("no locked account"))
    }

    /// VK1 (see the module docs).
    pub async fn unlock_with_sheet(
        &self,
        account: Option<&str>,
        reason: &str,
    ) -> anyhow::Result<()> {
        self.unlock_sheet(account, reason, true).await
    }

    /// VK1 without the finger: the secret must be typed (TW1 compares the
    /// security key's PIN with it).
    pub async fn unlock_with_sheet_typed(&self, account: &str, reason: &str) -> anyhow::Result<()> {
        self.unlock_sheet(Some(account), reason, false).await
    }

    async fn unlock_sheet(
        &self,
        account: Option<&str>,
        reason: &str,
        finger: bool,
    ) -> anyhow::Result<()> {
        let name = self.locked_account(account)?;
        let info = self
            .state
            .borrow()
            .accounts
            .iter()
            .find(|a| a.name == name)
            .cloned()
            .unwrap_or_default();
        if info.status == Status::Unlocked {
            return Ok(());
        }
        let id = self.sheet_id();
        if finger {
            self.finger_reader_check().await;
        }
        let mut finger = if finger {
            self.finger_offer(&name)
        } else {
            None
        };
        let mut run = finger
            .as_ref()
            .filter(|f| f.state == FingerState::Waiting)
            .map(|_| Run::start(&self.deps.reader));
        let accounts = vec![name.clone()];
        let r = async {
            let mut error = String::new();
            for _ in 0..TRIES {
                let err = std::mem::take(&mut error);
                let show = |f: &Option<Finger>| Sheet::Unlock {
                    account: name.clone(),
                    email: info.email.clone(),
                    server: info.server.clone(),
                    pin: info.pin,
                    reason: reason.to_string(),
                    error: err.clone(),
                    finger: f.clone(),
                };
                let mut rx = self
                    .post_sheet(id, show(&finger))
                    .await
                    .ok_or_else(|| anyhow!("no answer (is the sheets app there?)"))?;
                let a = loop {
                    let w = self
                        .wait_with_finger(
                            id,
                            &mut rx,
                            &mut run,
                            &accounts,
                            &mut finger,
                            &show,
                            WAIT,
                        )
                        .await;
                    match w {
                        Waited::Answer(a) => break a,
                        Waited::None => anyhow::bail!("no answer (is the sheets app there?)"),
                        Waited::Matched => match self.unlock_held(&name).await {
                            Ok(()) => {
                                self.sheet_update(id, show(&finger));
                                spectra_rt::time::sleep(Duration::from_millis(MATCHED_MS)).await;
                                return Ok(());
                            }
                            Err(e) => {
                                eprintln!("vault: {name}: no fingerprint unlock ({e:#})");
                                self.finger_forget(Some(&name), crate::fingerprint::Why::Expired);
                                finger = self.finger_offer(&name);
                                self.sheet_update(id, show(&finger));
                            }
                        },
                    }
                };
                if !a.ok {
                    anyhow::bail!("cancelled");
                }
                // The sheet never unlocks on its own word.
                if a.method == Method::Fingerprint {
                    continue;
                }
                match self.unlock(&name, Secret::text(a.secret), a.method).await {
                    Ok(()) => return Ok(()),
                    Err(e) => error = format!("{e:#}"),
                }
            }
            Err(anyhow!("{error}"))
        }
        .await;
        drop(run);
        self.sheet_done(id);
        r
    }
}
