//! When the vault locks itself (105): after `[vault.lock] idle_min`
//! without use (`Idle`), and before suspend or hibernate (`sleep`, logind's
//! PrepareForSleep on the system bus; read only). Spectra's screen lock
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

/// Sends `()` on every PrepareForSleep(true) until the bus goes away.
pub async fn sleep(tx: spectra_rt::sync::mpsc::UnboundedSender<()>) -> anyhow::Result<()> {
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
    while let Some(m) = s.next().await {
        if m.body().deserialize::<bool>().unwrap_or(false) && tx.send(()).is_err() {
            break;
        }
    }
    Ok(())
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
