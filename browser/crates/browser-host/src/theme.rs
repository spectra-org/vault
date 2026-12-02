//! The theme module: the toolbar icon in Spectra's colours. spectra-theming's
//! `icons` target writes `spectra-browser.svg` into its icon theme; the host
//! only reads it and sends it to the extension on every change, `null` when
//! it is gone (the extension then shows its packaged icon). Nothing goes the
//! other way.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use spectra_servicekit::env::{Env, set};

use crate::relay::{Out, send};

pub const MODULE: &str = "theme";

/// Below `$XDG_STATE_HOME`: the path contract of theming's icons.
const ICON: &str = "spectra/theming/share/icons/hicolor/scalable/apps/spectra-browser.svg";

/// An icon is a few hundred bytes; anything far bigger is not ours.
const MAX: u64 = 64 * 1024;

pub const EVERY: Duration = Duration::from_secs(2);

pub fn icon_path(env: Env) -> Option<PathBuf> {
    let state = match set(env, "XDG_STATE_HOME") {
        Some(x) => PathBuf::from(x),
        None => PathBuf::from(set(env, "HOME")?).join(".local/state"),
    };
    Some(state.join(ICON))
}

/// The SVG at `p`: a plain file (not a link), small, an `<svg`.
pub fn read(p: &Path) -> Option<String> {
    let m = std::fs::symlink_metadata(p).ok()?;
    if !m.file_type().is_file() || m.len() > MAX {
        return None;
    }
    let text = std::fs::read_to_string(p).ok()?;
    text.trim_start().starts_with("<svg").then_some(text)
}

pub fn message(svg: Option<&str>) -> Value {
    json!({"module": MODULE, "type": "icon", "svg": svg})
}

/// What was sent last; `poll` answers only on a change.
#[derive(Default)]
pub struct Watch {
    last: Option<Option<String>>,
}

impl Watch {
    pub fn poll(&mut self, p: &Path) -> Option<Value> {
        let now = read(p);
        if self.last.as_ref() == Some(&now) {
            return None;
        }
        let msg = message(now.as_deref());
        self.last = Some(now);
        Some(msg)
    }
}

/// Sends the icon at start and after each change, for the host's lifetime.
pub fn run(path: PathBuf, out: Out) {
    let mut w = Watch::default();
    loop {
        if let Some(m) = w.poll(&path) {
            send(&out, &m);
        }
        std::thread::sleep(EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn the_icon_follows_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("spectra-browser.svg");
        let mut w = Watch::default();
        assert_eq!(w.poll(&p).unwrap()["svg"], Value::Null, "gone: packaged");
        assert!(w.poll(&p).is_none(), "no change, nothing sent");
        std::fs::write(&p, "<svg>a</svg>").unwrap();
        let m = w.poll(&p).unwrap();
        assert_eq!(
            (m["module"].as_str(), m["type"].as_str()),
            (Some("theme"), Some("icon"))
        );
        assert_eq!(m["svg"], "<svg>a</svg>");
        assert!(w.poll(&p).is_none());
        std::fs::write(&p, "<svg>b</svg>").unwrap();
        assert_eq!(w.poll(&p).unwrap()["svg"], "<svg>b</svg>");
        std::fs::remove_file(&p).unwrap();
        assert_eq!(w.poll(&p).unwrap()["svg"], Value::Null);
    }

    #[test]
    fn only_a_small_plain_svg() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.svg");
        std::fs::write(&p, "not an svg").unwrap();
        assert!(read(&p).is_none());
        std::fs::write(&p, format!("<svg>{}</svg>", "a".repeat(70_000))).unwrap();
        assert!(read(&p).is_none(), "too big");
        let real = dir.path().join("real.svg");
        std::fs::write(&real, "<svg/>").unwrap();
        let link = dir.path().join("link.svg");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(read(&link).is_none(), "never through a link");
        assert_eq!(read(&real).as_deref(), Some("<svg/>"));
    }

    #[test]
    fn the_path_is_theming_s() {
        let e = |k: &str| match k {
            "HOME" => Some(OsString::from("/home/u")),
            _ => None,
        };
        assert_eq!(
            icon_path(&e).unwrap(),
            PathBuf::from(
                "/home/u/.local/state/spectra/theming/share/icons/hicolor/scalable/apps/spectra-browser.svg"
            )
        );
    }
}
