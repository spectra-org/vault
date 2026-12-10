//! The login session's "signed in" point (AS1 of 173): on the first unlock
//! of a session the service starts the systemd user target
//! `spectra-signed-in.target` (shipped by the shell's home-manager module),
//! so apps `WantedBy` it start once you're signed in. Port `SessionTarget`;
//! adapter `Systemd` (`systemctl --user start --no-block`, nothing without
//! a systemd user manager); `NoSession` until the real session sets it
//! (tests never reach the real user manager).

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::service::core::Core;

pub const TARGET: &str = "spectra-signed-in.target";

pub trait SessionTarget: Send + Sync {
    /// Starts `unit` without waiting for what it pulls in.
    fn start(&self, unit: &str) -> anyhow::Result<()>;
}

/// No session to tell (tests, no systemd).
pub struct NoSession;

impl SessionTarget for NoSession {
    fn start(&self, _unit: &str) -> anyhow::Result<()> {
        Ok(())
    }
}

/// The systemd user manager: only when systemd booted the machine and the
/// user manager's private socket is in `$XDG_RUNTIME_DIR` (none in
/// tools/sandbox's private runtime dir, so a check never reaches it).
pub struct Systemd;

impl Systemd {
    pub fn present() -> bool {
        let user = std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|d| Path::new(&d).join("systemd/private").exists());
        user && Path::new("/run/systemd/system").is_dir()
    }
}

impl SessionTarget for Systemd {
    fn start(&self, unit: &str) -> anyhow::Result<()> {
        if !Self::present() {
            return Ok(());
        }
        let out = Command::new("systemctl")
            .args(["--user", "start", "--no-block", unit])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()?;
        anyhow::ensure!(
            out.status.success(),
            "systemctl: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
        Ok(())
    }
}

/// The port and whether this session's target was started.
pub struct SignedIn {
    port: Mutex<Arc<dyn SessionTarget>>,
    started: AtomicBool,
}

impl Default for SignedIn {
    fn default() -> Self {
        Self {
            port: Mutex::new(Arc::new(NoSession)),
            started: AtomicBool::new(false),
        }
    }
}

impl SignedIn {
    pub fn set(&self, port: Arc<dyn SessionTarget>) {
        *self.port.lock().unwrap() = port;
    }
}

impl Core {
    /// An account just unlocked: the first time this session (and with
    /// `[session] signed_in_target`), start the target, in the background.
    pub(crate) fn signed_in(&self) {
        if !self.cfg().session.signed_in_target
            || self.signed_in.started.swap(true, Ordering::Relaxed)
        {
            return;
        }
        let port = self.signed_in.port.lock().unwrap().clone();
        spectra_rt::spawn_blocking(move || match port.start(TARGET) {
            Ok(()) => eprintln!("vault: signed in: {TARGET} started"),
            Err(e) => eprintln!("vault: signed in: {TARGET}: {e:#}"),
        });
    }
}

#[cfg(test)]
mod tests;
