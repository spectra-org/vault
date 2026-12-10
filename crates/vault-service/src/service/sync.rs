//! Syncing one open account: the session is taken out of the vault, synced
//! on the blocking pool and handed back (a lock in between wins). `tick`:
//! the idle lock and the periodic syncs.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::core::{Core, blocking};

impl Core {
    /// Once a second: idle lock and periodic syncs.
    pub async fn tick(self: &Arc<Self>) {
        let cfg = self.cfg();
        self.finger_tick();
        let open = self.vault.lock().unwrap().any_open();
        if open
            && self
                .idle
                .lock()
                .unwrap()
                .expired(cfg.lock.idle_min, Instant::now())
        {
            self.lock(None, "idle");
            return;
        }
        let every = Duration::from_secs(u64::from(cfg.sync.refresh_min) * 60);
        let due: Vec<String> = {
            let v = self.vault.lock().unwrap();
            let at = self.synced_at.lock().unwrap();
            v.names()
                .into_iter()
                .filter(|n| v.is_open(n) && at.get(n).is_none_or(|t| t.elapsed() >= every))
                .collect()
        };
        for n in due {
            let me = self.clone();
            spectra_rt::spawn(async move { me.sync(&n).await });
        }
    }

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
