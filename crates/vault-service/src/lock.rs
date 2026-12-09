//! When the vault locks itself (105): after `[vault.lock] idle_min`
//! without use (`Idle`), and before suspend or hibernate (`sleep`, logind's
//! PrepareForSleep on the system bus, with a delay inhibitor). Spectra's screen lock
//! comes from the shell (`screen_locked`), a manual lock from any client.

use std::time::{Duration, Instant};

/// Tracks the last use of a secret.
pub struct Idle {
    last: Instant,
}

impl Default for Idle {
    fn default() -> Self {
        Self {
            last: Instant::now(),
        }
    }
}

impl Idle {
    pub fn touch(&mut self) {
        self.last = Instant::now();
    }

    /// Unused for `idle_min` minutes (0: never).
    pub fn expired(&self, idle_min: u32, now: Instant) -> bool {
        idle_min > 0
            && now.duration_since(self.last) >= Duration::from_secs(u64::from(idle_min) * 60)
    }
}

/// A sleep is coming: whether it may be a hibernate, and the answer the
/// watch waits for before it lets the sleep go on.
pub struct Sleep {
    pub may_hibernate: bool,
    pub done: spectra_rt::sync::oneshot::Sender<()>,
}

/// How long the sleep waits for the service at most (logind's own cap,
/// InhibitDelayMaxSec, is 5 s by default).
const SLEEP_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Sends a `Sleep` on every PrepareForSleep(true) until the bus goes away.
/// Holds a logind delay inhibitor meanwhile, so the locks and the dropped
/// fingerprint keys happen before the machine sleeps (taken again after
/// each wake; without one, e.g. polkit says no, it races as before).
pub async fn sleep(tx: spectra_rt::sync::mpsc::UnboundedSender<Sleep>) -> anyhow::Result<()> {
    use spectra_rt::stream::StreamExt;
    let conn = zbus::Connection::system().await?;
    let proxy = zbus::Proxy::new(
        &conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .await?;
    let mut s = proxy.receive_signal("PrepareForSleep").await?;
    let mut inhibitor = inhibit(&proxy).await;
    while let Some(m) = s.next().await {
        if !m.body().deserialize::<bool>().unwrap_or(false) {
            inhibitor = inhibit(&proxy).await;
            continue;
        }
        let (done, wait) = spectra_rt::sync::oneshot::channel();
        let may_hibernate = may_hibernate(&proxy).await;
        if tx
            .send(Sleep {
                may_hibernate,
                done,
            })
            .is_err()
        {
            break;
        }
        let _ = spectra_rt::time::timeout(SLEEP_WAIT, wait).await;
        drop(inhibitor.take());
    }
    Ok(())
}

/// A delay lock on sleep (None when logind or polkit says no).
async fn inhibit(proxy: &zbus::Proxy<'_>) -> Option<zbus::OwnedFd> {
    let r: zbus::Result<zbus::OwnedFd> = proxy
        .call(
            "Inhibit",
            &(
                "sleep",
                "Spectra vault",
                "Locks the vault before sleep",
                "delay",
            ),
        )
        .await;
    r.map_err(|e| eprintln!("vault: no sleep inhibitor ({e})"))
        .ok()
}

/// Whether this machine can hibernate at all: logind's PrepareForSleep
/// does not say which sleep comes, so any sleep may be one then.
async fn may_hibernate(proxy: &zbus::Proxy<'_>) -> bool {
    for m in ["CanHibernate", "CanHybridSleep", "CanSuspendThenHibernate"] {
        let r: zbus::Result<String> = proxy.call(m, &()).await;
        match r {
            Ok(s) if s == "yes" || s == "challenge" => return true,
            Ok(_) => {}
            // Unknown: the safe side.
            Err(_) => return true,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_expiry() {
        let mut i = Idle::default();
        let now = Instant::now();
        assert!(!i.expired(15, now));
        assert!(i.expired(15, now + Duration::from_secs(15 * 60)));
        assert!(!i.expired(0, now + Duration::from_secs(1 << 20)));
        i.touch();
        assert!(!i.expired(1, Instant::now()));
    }
}
