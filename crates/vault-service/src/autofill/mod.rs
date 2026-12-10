//! Fill (105, phase "autofill"): a hotkey fills a login into the focused
//! app. Ports: `window::WindowProbe` (the focused window: Hyprland),
//! `field::FieldProbe` (its focused field and page host: adapter
//! `atspi::AtSpi`); `matching` picks the logins; `fill` runs it on the
//! service's `Core` (WL1 sheet, then the existing Typer or Clipboard).
//! Round 3 (AF1): `atspi::watch` follows the focus, `classify` tells login
//! fields, `bubble` shows the autofill sheet (`sheet`) under the field and fills,
//! `a11y` turns the session's accessibility on while autofill is on;
//! `rules` matches a login's URIs by their own rules, `follow` keeps the
//! bubble with its window (events from `hypr`), `anchor` ends a bubble
//! whose field is gone, `pending` tries a focused field again that could
//! not be offered yet (no size, no extension report).
//! Per-toolkit findings: README.md, "Fill".

pub mod a11y;
pub mod anchor;
pub mod atspi;
pub mod binds;
pub mod bubble;
pub mod classify;
pub mod cross;
pub mod direct;
pub mod field;
pub mod fill;
mod finger;
pub mod follow;
pub mod forms;
pub mod hypr;
pub mod log;
pub mod matching;
pub mod page;
mod page_fill;
mod pending;
pub mod request;
pub mod rules;
pub mod sheet;
mod state;
mod target;
pub mod window;

use std::sync::Arc;

use spectra_vault_core::config::Trigger;

pub use fill::Ports;

use crate::service::Core;

/// The marker file of the accessibility switch (`a11y`).
pub fn a11y_marker() -> Option<std::path::PathBuf> {
    spectra_vault_core::paths::state_dir(&spectra_vault_core::paths::env).map(|d| d.join("a11y-on"))
}

/// Whether the config has the focus watched (the AT-SPI listener runs).
pub fn watches(cfg: &spectra_vault_core::config::Config) -> bool {
    cfg.enable && cfg.autofill.enable && cfg.autofill.trigger == Trigger::Focus
}

/// Starts autofill for the config: the accessibility switch, then (when
/// on) the focus watcher and the task that turns its events into bubbles.
/// The real session only (the service's `session`).
pub fn start(core: &Arc<Core>) -> Option<spectra_rt::JoinHandle<()>> {
    let cfg = core.cfg();
    let on = cfg.enable && cfg.autofill.enable;
    if let Some(m) = a11y_marker() {
        let want = on && cfg.autofill.accessibility;
        spectra_rt::spawn(async move { a11y::apply(want, &m).await });
    }
    // `trigger = "key"`: no listener; the fill key asks for the field then.
    // The switch stays on all the same: apps build their trees only when
    // it is on as they start, so turning it on at the key would be late.
    if !on || !watches(&cfg) {
        return None;
    }
    let core = core.clone();
    Some(spectra_rt::spawn(async move {
        let (tx, mut rx) = spectra_rt::sync::mpsc::unbounded_channel();
        let (wtx, mut windows) = spectra_rt::sync::mpsc::unbounded_channel();
        // Dropped with this task: the watchers stop with it.
        let mut tasks = spectra_rt::JoinSet::new();
        tasks.spawn(atspi::watch::run(tx));
        if let Some(path) = hypr::socket_path() {
            tasks.spawn(hypr::run(path, wtx.clone()));
        }
        let poll = core.clone();
        tasks.spawn(async move {
            loop {
                spectra_rt::time::sleep(follow::POLL).await;
                if poll.autofill_showing() && wtx.send(hypr::Change::Poll).is_err() {
                    return;
                }
            }
        });
        // An account opened (or its logins changed) after the field got
        // the focus: offer it now (a vault locked at login).
        let mut state = core.state.subscribe();
        let mut seen = follow::recheck_key(&state.borrow());
        core.autofill_read_binds().await;
        loop {
            spectra_rt::select! {
                ev = rx.recv() => match ev {
                    Some(ev) => core.autofill_event(ev).await,
                    None => break,
                },
                Some(c) = windows.recv() => match c {
                    hypr::Change::Windows => {
                        core.autofill_anchor().await;
                        core.autofill_window().await;
                    }
                    hypr::Change::Poll => core.autofill_window().await,
                    hypr::Change::Layer => core.autofill_layer(),
                    hypr::Change::Grab(open) => core.autofill_grab(open).await,
                    hypr::Change::Config => core.autofill_read_binds().await,
                },
                Ok(()) = state.changed() => {
                    let now = follow::recheck_key(&state.borrow());
                    if now != seen {
                        seen = now;
                        core.autofill_recheck().await;
                    }
                },
            }
        }
    }))
}

#[cfg(test)]
pub(crate) mod bubble_tests;
#[cfg(test)]
mod cross_tests;
#[cfg(test)]
mod fallback_tests;
#[cfg(test)]
mod finger_tests;
#[cfg(test)]
mod follow_tests;
#[cfg(test)]
mod grab_tests;
#[cfg(test)]
mod key_tests;
#[cfg(test)]
mod locked_tests;
#[cfg(test)]
mod nohost_tests;
#[cfg(test)]
mod page_fill_tests;
#[cfg(test)]
mod pending_tests;
#[cfg(test)]
mod refocus_tests;
#[cfg(test)]
mod scope_tests;
#[cfg(test)]
mod stale_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod visible_tests;
#[cfg(test)]
mod zen_tests;
