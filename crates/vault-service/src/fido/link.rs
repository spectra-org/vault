//! The connection to spectra-fido-helper (105 phase 3): a unix
//! SOCK_SEQPACKET socket where every datagram is one 64-byte CTAPHID
//! report, both ways; connecting creates our virtual key, closing removes
//! it. A reader thread turns datagrams into a channel (the runtime has no
//! seqpacket sockets); writes are single small `send`s.

use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;
use std::sync::Arc;

use rustix::net::{
    AddressFamily, RecvFlags, SendFlags, Shutdown, SocketAddrUnix, SocketFlags, SocketType,
};
use spectra_rt::sync::mpsc;
use spectra_vault_fido::hid::REPORT_LEN;

pub type Report = [u8; REPORT_LEN];

/// One live connection: reports in through `rx`, out through `send`.
pub struct Link {
    fd: Arc<OwnedFd>,
    pub rx: mpsc::UnboundedReceiver<Report>,
}

impl Link {
    /// Connects to the helper's socket; the reader thread runs until the
    /// helper hangs up or the link is dropped.
    pub fn connect(path: &Path) -> std::io::Result<Self> {
        let fd = rustix::net::socket_with(
            AddressFamily::UNIX,
            SocketType::SEQPACKET,
            SocketFlags::CLOEXEC,
            None,
        )?;
        rustix::net::connect(&fd, &SocketAddrUnix::new(path)?)?;
        Ok(Self::from_fd(fd))
    }

    /// A link over an already connected seqpacket socket (tests).
    pub fn from_fd(fd: OwnedFd) -> Self {
        let fd = Arc::new(fd);
        let (tx, rx) = mpsc::unbounded_channel();
        let reader = fd.clone();
        std::thread::Builder::new()
            .name("vault-fido-link".into())
            .spawn(move || {
                let mut buf = [0u8; 256];
                loop {
                    match rustix::net::recv(reader.as_fd(), &mut buf[..], RecvFlags::empty()) {
                        Ok((0, _)) => break,
                        Ok((n, _)) if n == REPORT_LEN => {
                            let mut r = [0u8; REPORT_LEN];
                            r.copy_from_slice(&buf[..n]);
                            if tx.send(r).is_err() {
                                break;
                            }
                        }
                        Ok(_) => {} // not a report: dropped
                        Err(rustix::io::Errno::INTR) => {}
                        Err(_) => break,
                    }
                }
            })
            .expect("spawning the passkey link thread");
        Self { fd, rx }
    }

    /// Sends one report to the host.
    pub fn send(&self, r: &Report) -> std::io::Result<()> {
        rustix::net::send(self.fd.as_fd(), r, SendFlags::NOSIGNAL)?;
        Ok(())
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // Wakes the reader thread; the helper removes our device.
        let _ = rustix::net::shutdown(self.fd.as_fd(), Shutdown::Both);
    }
}
