//! Syncing one open account: the session is taken out of the vault, synced
//! on the blocking pool and handed back (a lock in between wins).

use std::time::Instant;

use super::core::{Core, blocking};

impl Core {
    /// Syncs one open account (no-op when locked or already syncing).
    pub async fn sync(&self, account: &str) {
        self.synced_at
            .lock()
            .unwrap()
            .insert(account.to_string(), Instant::now());
        let Some((mut session, mut rec, generation)) =
            self.vault.lock().unwrap().take_session(account)
        else {
            return;
        };
        let r = blocking(move || {
            let r = session.sync(&mut rec);
            (session, rec, r)
        })
        .await;
        let Ok((session, rec, result)) = r else {
            return;
        };
        if let Err(e) = &result {
            eprintln!("vault: {account}: sync failed: {e:#}");
        }
        if let Err(e) = self
            .vault
            .lock()
            .unwrap()
            .synced(account, generation, session, rec, result)
        {
            eprintln!("vault: {account}: {e:#}");
        }
        self.publish();
    }
}
