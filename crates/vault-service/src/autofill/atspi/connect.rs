//! Reaching the accessibility bus at a session's start, when it may not be
//! there yet: the address from `AT_SPI_BUS_ADDRESS` (a stale one, left in
//! the environment by an earlier bus, falls back to asking), else
//! `org.a11y.Bus.GetAddress` on the session bus (which starts the bus).
//! Each cause of a failure is logged once (`log_once`); with
//! `SPECTRA_VAULT_DEBUG=1` (or the older `SPECTRA_VAULT_FILL_DEBUG=1`)
//! every time.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use zbus::Connection;

use super::{bus_address_asked, debug};

static SEEN: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);

/// Logs `msg` the first time `cause` happens (always with debug).
pub(crate) fn log_once(cause: &'static str, msg: &str) {
    let first = SEEN
        .lock()
        .map(|mut s| s.get_or_insert_with(HashSet::new).insert(cause))
        .unwrap_or(true);
    if first || debug() {
        eprintln!("vault: autofill: {msg}");
    }
}

/// Forgets `cause` (it works now): a later failure is logged again.
pub(crate) fn clear_once(cause: &'static str) {
    if let Ok(mut s) = SEEN.lock()
        && let Some(s) = s.as_mut()
    {
        s.remove(cause);
    }
}

/// A connection to the accessibility bus.
pub(crate) async fn connect() -> anyhow::Result<Connection> {
    if let Ok(a) = std::env::var("AT_SPI_BUS_ADDRESS")
        && !a.is_empty()
    {
        match zbus::connection::Builder::address(a.as_str()).build().await {
            Ok(c) => return Ok(c),
            Err(e) => log_once(
                "stale-address",
                &format!("AT_SPI_BUS_ADDRESS does not answer ({e}); asking the session bus"),
            ),
        }
    }
    let a = bus_address_asked().await?;
    Ok(zbus::connection::Builder::address(a.as_str())
        .build()
        .await?)
}

/// The waits between tries while the bus is away: quick at first (a
/// session starting), then every 5 s.
pub(crate) fn backoff(tries: u32) -> Duration {
    Duration::from_millis((250u64 << tries.min(5)).min(5000))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backs_off_to_five_seconds() {
        assert_eq!(backoff(0), Duration::from_millis(250));
        assert_eq!(backoff(1), Duration::from_millis(500));
        assert_eq!(backoff(4), Duration::from_millis(4000));
        assert_eq!(backoff(5), Duration::from_secs(5));
        assert_eq!(backoff(40), Duration::from_secs(5));
    }
}
