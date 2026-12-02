//! Writing to an account's server (passkeys, 105 phase 3; items, round
//! 3): borrow the account's session (waiting for a sync in flight), run
//! the write on the blocking pool, then sync so items and cache show it.
//! A failed write hands the session back and keeps the old items.

use std::time::Duration;

use anyhow::anyhow;

use super::Core;
use crate::vault::provider::{AccountRecord, Session};

/// How long to wait for the session (a sync may hold it).
const WAIT: Duration = Duration::from_secs(20);

pub async fn write<T: Send + 'static>(
    core: &Core,
    account: &str,
    f: impl FnOnce(&mut dyn Session, &mut AccountRecord, &str) -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    let until = std::time::Instant::now() + WAIT;
    let (mut session, mut rec, generation) = loop {
        if let Some(s) = core.vault.lock().unwrap().take_session(account) {
            break s;
        }
        if !core.vault.lock().unwrap().is_open(account) {
            return Err(anyhow!("{account} is locked"));
        }
        if std::time::Instant::now() >= until {
            return Err(anyhow!("{account} is busy"));
        }
        spectra_rt::time::sleep(Duration::from_millis(100)).await;
    };
    let cache = core
        .vault
        .lock()
        .unwrap()
        .cached_sync(account)?
        .unwrap_or_default();
    let r = spectra_rt::spawn_blocking(move || {
        let done = f(session.as_mut(), &mut rec, &cache);
        // A conflict ("changed elsewhere") also syncs: the next try works.
        let conflict = matches!(&done, Err(e) if format!("{e:#}").contains("changed elsewhere"));
        let synced = match &done {
            Ok(_) => Some(session.sync(&mut rec)),
            Err(_) if conflict => Some(session.sync(&mut rec)),
            Err(_) => None,
        };
        (session, rec, done, synced)
    })
    .await
    .map_err(|_| anyhow!("internal task failed"))?;
    let (session, rec, done, synced) = r;
    {
        let mut v = core.vault.lock().unwrap();
        match synced {
            None => v.give_back(account, generation, session, rec),
            Some(result) => {
                if let Err(e) = v.synced(account, generation, session, rec, result) {
                    eprintln!("vault: {account}: {e:#}");
                }
                v.touched();
            }
        }
    }
    core.publish();
    done
}
