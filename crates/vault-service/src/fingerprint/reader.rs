//! The reader port (`Reader`) and its adapter over fprintd (`Fprintd`).
//! The service verifies by itself: Claim(""), VerifyStart("any"), the
//! VerifyStatus signal, VerifyStop, Release. Never the shell, never PAM;
//! only the `verify` polkit action (allowed for an active local session).

use spectra_rt::BoxFuture;
use spectra_rt::sync::mpsc::UnboundedSender;

use super::fprintd::{self, DeviceProxy, ManagerProxy};

/// What the reader did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// A finger is on it.
    Reading,
    /// An unusable scan (`fprintd::retry_hint`); it listens on.
    Retry(&'static str),
    /// Not one of this user's fingers; it listens again.
    NoMatch,
    /// One of this user's fingers. The run ends.
    Matched,
    /// The reader can't be used (`fprintd::failure`). The run ends.
    Unavailable(&'static str),
}

/// Verifies any enrolled finger of this user until a match or the reader
/// can't be used, sending each event; after a no-match it listens again.
/// Dropping the future stops the verify and releases the reader.
pub trait Reader: Send + Sync {
    fn verify(&self, tx: UnboundedSender<Event>) -> BoxFuture<'static, ()>;
    /// Whether a reader with an enrolled finger of this user is there (asked
    /// without claiming it). Without one the sheets say nothing about a
    /// finger; a failed or denied question counts as there.
    fn present(&self) -> BoxFuture<'static, bool> {
        Box::pin(async { true })
    }
}

/// No reader (tests, and the default where none is wired).
pub struct NoReader;

impl Reader for NoReader {
    fn verify(&self, tx: UnboundedSender<Event>) -> BoxFuture<'static, ()> {
        Box::pin(async move {
            let _ = tx.send(Event::Unavailable("no_service"));
        })
    }
}

/// fprintd on the system bus, or on `address` (the tests' private bus).
pub struct Fprintd {
    address: Option<String>,
}

impl Fprintd {
    pub fn system() -> Self {
        Self { address: None }
    }

    pub fn at(address: &str) -> Self {
        Self {
            address: Some(address.to_string()),
        }
    }
}

impl Reader for Fprintd {
    fn present(&self) -> BoxFuture<'static, bool> {
        let address = self.address.clone();
        Box::pin(async move {
            match ask(address).await {
                Ok(()) => true,
                Err(e) => !fprintd::absent(fprintd::failure(&e)),
            }
        })
    }

    fn verify(&self, tx: UnboundedSender<Event>) -> BoxFuture<'static, ()> {
        let address = self.address.clone();
        Box::pin(async move {
            if let Err(e) = run(address, &tx).await {
                let _ = tx.send(Event::Unavailable(fprintd::failure(&e)));
            }
        })
    }
}

/// Stops and releases a claimed reader when the run ends, also when its
/// future is dropped (a sheet answered with the PIN, cancelled, timed out).
/// Its own connection goes with it: fprintd also releases a claim whose
/// client left the bus.
struct Claimed(Option<DeviceProxy<'static>>);

impl Drop for Claimed {
    fn drop(&mut self) {
        if let Some(dev) = self.0.take() {
            spectra_rt::spawn(async move {
                let _ = dev.verify_stop().await;
                let _ = dev.release().await;
            });
        }
    }
}

async fn connect(address: Option<String>) -> zbus::Result<zbus::Connection> {
    match address {
        None => zbus::Connection::system().await,
        Some(a) => zbus::connection::Builder::address(a.as_str()).build().await,
    }
}

/// The default reader and this user's fingers, read-only.
async fn ask(address: Option<String>) -> zbus::Result<()> {
    let conn = connect(address).await?;
    let path = ManagerProxy::new(&conn).await?.get_default_device().await?;
    let dev = DeviceProxy::builder(&conn).path(path).build().await?;
    dev.list_enrolled_fingers("").await?;
    Ok(())
}

async fn run(address: Option<String>, tx: &UnboundedSender<Event>) -> zbus::Result<()> {
    use spectra_rt::stream::StreamExt;
    // A connection of its own per run: dropped with the run, so fprintd
    // never keeps a claim of ours.
    let conn = connect(address).await?;
    let path = ManagerProxy::new(&conn).await?.get_default_device().await?;
    let dev = DeviceProxy::builder(&conn).path(path).build().await?;
    // Asks before claiming: no claim (and no reader light) without a finger.
    dev.list_enrolled_fingers("").await?;
    let mut status = dev.receive_verify_status().await?;
    let mut present = dev.receive_finger_present_changed().await;
    dev.claim("").await?;
    let mut claimed = Claimed(Some(dev.clone()));
    loop {
        dev.verify_start("any").await?;
        loop {
            spectra_rt::select! {
                s = status.next() => {
                    let Some(s) = s else {
                        let _ = tx.send(Event::Unavailable("no_service"));
                        return Ok(());
                    };
                    let Ok(args) = s.args() else { continue };
                    match (args.result(), *args.done()) {
                        (&"verify-match", _) => {
                            claimed.0 = None;
                            let _ = dev.verify_stop().await;
                            let _ = dev.release().await;
                            let _ = tx.send(Event::Matched);
                            return Ok(());
                        }
                        (&"verify-no-match", _) => {
                            let _ = tx.send(Event::NoMatch);
                            let _ = dev.verify_stop().await;
                            break;
                        }
                        (r, false) => {
                            if let Some(h) = fprintd::retry_hint(r) {
                                let _ = tx.send(Event::Retry(h));
                            }
                        }
                        (r, true) => {
                            let why = if *r == "verify-disconnected" { "no_reader" } else { "other" };
                            let _ = tx.send(Event::Unavailable(why));
                            return Ok(());
                        }
                    }
                },
                p = present.next() => {
                    if let Some(p) = p
                        && p.get().await.unwrap_or(false)
                    {
                        let _ = tx.send(Event::Reading);
                    }
                },
            }
            if tx.is_closed() {
                return Ok(());
            }
        }
    }
}
