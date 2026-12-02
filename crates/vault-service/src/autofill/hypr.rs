//! Port: "the windows changed" (adapter: Hyprland's event socket,
//! `.socket2.sock`). Only an event's name is read; its data (titles in
//! `activewindow` and `windowtitle`) is dropped at parse (009). The bubble
//! then asks the focused window again (`window::WindowProbe`).
//! A direct socket like `window.rs`'s `hyprctl`: the vault is its own app
//! and does not reach the daemon's `spectra-org/shell/crates/hyprland`.

use std::path::PathBuf;
use std::time::Duration;

use spectra_rt::io::{AsyncBufReadExt, BufReader, NextLine};
use spectra_rt::sync::mpsc::UnboundedSender;

/// Events after which the field's window may be hidden, moved or no
/// longer focused.
const WATCHED: [&str; 22] = [
    "workspace",
    "workspacev2",
    "focusedmon",
    "focusedmonv2",
    "activewindowv2",
    "openwindow",
    "closewindow",
    "movewindow",
    "movewindowv2",
    "changefloatingmode",
    "fullscreen",
    "moveworkspace",
    "moveworkspacev2",
    "activespecial",
    "activespecialv2",
    "monitoradded",
    "monitoraddedv2",
    "monitorremoved",
    "monitorremovedv2",
    "minimized",
    "pin",
    "togglegroup",
];

/// What an event means for the bubble.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The windows changed: ask the focused one again.
    Windows,
    /// Another layer (the launcher, a panel) opened: it may take the
    /// keyboard, so the bubble goes.
    Layer,
    /// The poll while a bubble shows (a dragged window sends no event):
    /// the window only, never the accessibility bus.
    Poll,
    /// A Spectra layer that has the keyboard while it is mapped opened
    /// (true) or closed (false): no bubble meanwhile.
    Grab(bool),
    /// Hyprland reloaded its config: the fill key may be bound anew.
    Config,
}

/// Spectra's layers that are mapped only while they hold the keyboard.
/// Others (the bar, the dock, the music dock) stay mapped and only
/// sometimes take it: they count as `Layer`.
const KEYBOARD_LAYERS: [&str; 4] = [
    "spectra-launcher",
    "spectra-area-picker",
    "spectra-wallpaper-picker",
    "spectra-home",
];

/// Whether an event line is one of `WATCHED` (its data is not looked at).
pub fn relevant(line: &str) -> bool {
    change(line) == Some(Change::Windows)
}

/// The change an event line is about; `openlayer`'s data is a layer
/// namespace (the vault's own layers don't count).
pub fn change(line: &str) -> Option<Change> {
    let (name, data) = line.split_once(">>")?;
    if WATCHED.contains(&name) {
        return Some(Change::Windows);
    }
    if name == "configreloaded" {
        return Some(Change::Config);
    }
    let grabs = KEYBOARD_LAYERS.contains(&data.trim());
    match name {
        "openlayer" if grabs => Some(Change::Grab(true)),
        "closelayer" if grabs => Some(Change::Grab(false)),
        "openlayer" if !data.starts_with("spectra-vault") => Some(Change::Layer),
        _ => None,
    }
}

/// The event socket of the Hyprland instance this session runs in.
pub fn socket_path() -> Option<PathBuf> {
    let sig = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|d| d.join("hypr").join(&sig).exists())
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    Some(runtime.join("hypr").join(sig).join(".socket2.sock"))
}

/// Sends each change until `tx` closes; reconnects every
/// 2 s while the socket is away.
pub async fn run(path: PathBuf, tx: UnboundedSender<Change>) {
    loop {
        if let Ok(s) = spectra_rt::net::UnixStream::connect(&path).await {
            let mut lines = BufReader::new(s).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(c) = change(&line)
                    && tx.send(c).is_err()
                {
                    return;
                }
            }
        }
        if tx.is_closed() {
            return;
        }
        spectra_rt::time::sleep(Duration::from_secs(2)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_only() {
        assert!(relevant("workspace>>2"));
        assert!(relevant("activewindowv2>>55d1"));
        assert!(relevant("movewindowv2>>55d1,3,3"));
        assert!(!relevant("activewindow>>firefox,Inbox — secret"));
        assert!(!relevant("windowtitle>>55d1"));
        assert!(!relevant("garbage"));
        assert_eq!(
            change("openlayer>>spectra-launcher"),
            Some(Change::Grab(true))
        );
        assert_eq!(change("openlayer>>other-launcher"), Some(Change::Layer));
        assert_eq!(change("openlayer>>spectra-vault-autofill"), None);
        assert_eq!(change("closelayer>>other-launcher"), None);
        assert_eq!(change("workspace>>2"), Some(Change::Windows));
        assert_eq!(change("configreloaded>>"), Some(Change::Config));
    }

    #[spectra_rt::test]
    async fn a_fake_socket_feeds_the_watched_events() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".socket2.sock");
        let listener = spectra_rt::net::UnixListener::bind(&path).unwrap();
        let (tx, mut rx) = spectra_rt::sync::mpsc::unbounded_channel();
        let task = spectra_rt::spawn(run(path, tx));
        let (mut s, _) = listener.accept().await.unwrap();
        use spectra_rt::io::AsyncWriteExt;
        s.write_all(
            b"activewindow>>zen,Secret title\nworkspace>>3\nwindowtitle>>1\nmovewindowv2>>1,2,2\n",
        )
        .await
        .unwrap();
        let got = spectra_rt::time::timeout(Duration::from_secs(5), async {
            rx.recv().await;
            rx.recv().await;
        })
        .await;
        assert!(got.is_ok(), "two watched events");
        assert!(rx.try_recv().is_err(), "the others are dropped");
        task.abort();
    }
}
