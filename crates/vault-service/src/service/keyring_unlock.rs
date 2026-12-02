//! The keyring unlock at service start (105, 111): with `[unlock] keyring`
//! every signed-in, locked account opens from its user key in the keyring.
//! A read never prompts: while the keyring is locked (an autologin before
//! the lock screen's PAM run) the service waits for it to unlock, then
//! opens the accounts by itself. Once per service start: an account the
//! user locks later stays locked.

use std::sync::Arc;

use spectra_secret::SecretError;
use spectra_vault_core::protocol::Method;

use super::core::{Core, keyring_key};
use crate::secret::Secret;

/// Signed-in accounts that are not open yet.
fn locked_accounts(core: &Core) -> Vec<String> {
    let v = core.vault.lock().unwrap();
    v.names()
        .into_iter()
        .filter(|n| !v.is_open(n))
        .filter(|n| v.record(n).is_some_and(|r| core.usable(&r)))
        .collect()
}

pub async fn at_start(core: Arc<Core>) {
    if !core.cfg().unlock.keyring {
        return;
    }
    let Some(first) = locked_accounts(&core).into_iter().next() else {
        return;
    };
    if core.deps.keyring.get(&keyring_key(&first)).await == Err(SecretError::Locked) {
        eprintln!("vault: waiting for the keyring to unlock");
        core.deps.keyring.wait_unlocked().await;
    }
    if !core.cfg().unlock.keyring {
        return;
    }
    for account in locked_accounts(&core) {
        match core
            .unlock(&account, Secret::text(String::new()), Method::Password)
            .await
        {
            Ok(()) => {}
            Err(e) => eprintln!("vault: {account}: no keyring unlock ({e:#})"),
        }
    }
}
