//! An app's "Fill from vault" button (VS1 of 173): `fill_request {class,
//! url}`. The vault checks who asks (a window class of `[fill]
//! request_classes` that has the focus and belongs to the asking process),
//! then runs the Fill of `fill.rs` for that window with the server's host
//! as its page: the WL1 sheet, pre-searched, and on "type" user name, Tab,
//! password typed into the window (VA1: no secret goes back over the
//! socket). One request at a time, and at most one per `GAP`.

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use spectra_rt::time::Instant;

use anyhow::{anyhow, bail, ensure};

use super::field::{FieldKind, Focused};
use crate::service::core::Core;

/// The least time between two requests' starts.
pub const GAP: Duration = Duration::from_secs(2);

/// The running request and when the last one started.
#[derive(Default)]
pub struct Requests {
    state: Mutex<(bool, Option<Instant>)>,
}

/// Held while a request runs.
pub struct Running<'a>(&'a Requests);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().0 = false;
    }
}

impl Requests {
    pub fn begin(&self, now: Instant) -> anyhow::Result<Running<'_>> {
        let mut s = self.state.lock().unwrap();
        ensure!(!s.0, "busy: another fill request is open");
        if let Some(t) = s.1 {
            ensure!(now.duration_since(t) >= GAP, "too many fill requests");
        }
        *s = (true, Some(now));
        Ok(Running(self))
    }
}

/// Whether the asking process (the socket peer) is the window's own or a
/// child of it (a CLI the app runs): `parent` reads a pid's parent.
pub fn asked_by(window_pid: u32, peer: Option<u32>, parent: impl Fn(u32) -> Option<u32>) -> bool {
    match peer {
        Some(p) if window_pid > 0 => p == window_pid || parent(p) == Some(window_pid),
        _ => false,
    }
}

/// The parent pid from `/proc/<pid>/stat`.
pub fn proc_parent(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    crate::browser::peer::parent(&stat)
}

/// The address without query and fragment (what URI rules see).
fn page_url(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or_default().to_string()
}

impl Core {
    /// `fill_request` from socket peer `peer`; the note is for a toast.
    pub async fn fill_request(
        self: &Arc<Self>,
        peer: Option<u32>,
        class: &str,
        url: &str,
        app: &str,
    ) -> anyhow::Result<String> {
        let cfg = self.cfg();
        ensure!(cfg.fill.request, "fill requests are off ([fill] request)");
        ensure!(
            cfg.fill.request_from(class),
            "not a window class that may ask ([fill] request_classes)"
        );
        let host = crate::vault::item::host(url)
            .ok_or_else(|| anyhow!("no server address to fill for"))?;
        let _running = self.requests.begin(Instant::now())?;
        let window = self.fill_ports.lock().unwrap().window.clone();
        let win = spectra_rt::spawn_blocking(move || window.active())
            .await
            .ok()
            .flatten()
            .ok_or_else(|| anyhow!("no focused window"))?;
        if !win.class.eq_ignore_ascii_case(class) || !asked_by(win.pid, peer, proc_parent) {
            super::log::line(format_args!(
                "fill request from {class}: refused, the focused window ({}) is not the asker's",
                win.class
            ));
            bail!("the asking window does not have the focus");
        }
        let name = match app.trim() {
            "" => super::fill::app_name(class),
            a => a.to_string(),
        };
        // The app's form: a user name field has the focus.
        let focused = Focused {
            kind: FieldKind::Text,
            host: Some(host),
            url: Some(page_url(url)),
        };
        self.fill_window(win, focused, true, Some(&name)).await
    }
}

#[cfg(test)]
#[path = "request_tests.rs"]
mod tests;
