//! Port `PageProbe`: the page origin of an app whose accessibility tree
//! has no address. Adapter `QuteBridge`: qutebrowser (QtWebEngine through
//! Qt's bridge has no Document interface) with the vault's hook
//! (`hooks/qutebrowser.py`), which keeps one file per process
//! holding the focused window's origin (scheme, host, port; never a path,
//! a title or history) and removes it when no window of it has the focus.

use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

use spectra_vault_core::browser::web_origin;

pub trait PageProbe: Send + Sync {
    /// The origin (`https://github.com`) of the page in the focused window
    /// of process `pid`, when its app reports one.
    fn origin(&self, pid: u32) -> Option<String>;
    /// Fills the focused field of process `pid`'s page by its DOM (blocking;
    /// the app refuses another origin). None: the app can't (no bridge):
    /// the caller types instead.
    fn fill(&self, _pid: u32, _fill: &PageFill) -> Option<anyhow::Result<()>> {
        None
    }
}

/// A fill for a page (`PageProbe::fill`); the values leave only to the app.
#[derive(serde::Serialize)]
pub struct PageFill {
    pub origin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    pub submit: bool,
}

impl std::fmt::Debug for PageFill {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PageFill({})", self.origin)
    }
}

/// No page reports (tests, no runtime dir).
pub struct NoPages;

impl PageProbe for NoPages {
    fn origin(&self, _pid: u32) -> Option<String> {
        None
    }
}

/// A fixed origin for every pid (tests).
pub struct FixedPage(pub String);

impl PageProbe for FixedPage {
    fn origin(&self, _pid: u32) -> Option<String> {
        Some(self.0.clone())
    }
}

pub struct QuteBridge {
    pub dir: Option<PathBuf>,
}

impl Default for QuteBridge {
    fn default() -> Self {
        Self {
            dir: spectra_vault_core::paths::qutebrowser_pages(&spectra_vault_core::paths::env),
        }
    }
}

impl PageProbe for QuteBridge {
    fn origin(&self, pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        let path = self.dir.as_ref()?.join(pid.to_string());
        let meta = std::fs::symlink_metadata(&path).ok()?;
        // Ours, a plain file, and written by this process's life (a file
        // left by a crash must not speak for a new process with its pid).
        let started = std::fs::metadata(format!("/proc/{pid}")).ok()?.mtime();
        if !meta.is_file()
            || meta.uid() != rustix::process::getuid().as_raw()
            || meta.len() > 512
            || meta.mtime() < started
        {
            return None;
        }
        let text = std::fs::read_to_string(&path).ok()?;
        bare_origin(text.trim())
    }

    fn fill(&self, pid: u32, fill: &PageFill) -> Option<anyhow::Result<()>> {
        use std::io::{BufRead, Write};
        if pid == 0 {
            return None;
        }
        let path = self.dir.as_ref()?.join(format!("{pid}.sock"));
        // The user's own socket only (its folder is the user's alone too).
        let meta = std::fs::symlink_metadata(&path).ok()?;
        if meta.uid() != rustix::process::getuid().as_raw() {
            return None;
        }
        let mut s = std::os::unix::net::UnixStream::connect(&path).ok()?;
        Some((|| {
            s.set_read_timeout(Some(FILL_ANSWER))?;
            s.set_write_timeout(Some(FILL_ANSWER))?;
            let mut line = serde_json::to_vec(fill)?;
            line.push(b'\n');
            let sent = s.write_all(&line);
            line.fill(0);
            sent?;
            let mut answer = String::new();
            std::io::BufReader::new(&s).read_line(&mut answer)?;
            #[derive(serde::Deserialize)]
            struct Answer {
                ok: bool,
                #[serde(default)]
                error: String,
            }
            let a: Answer = serde_json::from_str(&answer)
                .map_err(|_| anyhow::anyhow!("qutebrowser did not answer the fill"))?;
            anyhow::ensure!(a.ok, "qutebrowser refused the fill: {}", a.error);
            Ok(())
        })())
    }
}

/// How long a fill waits for qutebrowser (it waits up to 1.5 s for the
/// focus to come back itself).
const FILL_ANSWER: std::time::Duration = std::time::Duration::from_secs(4);

/// Browsers whose accessibility tree never says the page (qutebrowser).
/// Only their login fields get the page-less bubble ("Other logins…"
/// alone): elsewhere a field without a page (an `about:` page, a frame
/// without an address) is no reason to offer every login.
pub fn tells_no_page(class: &str) -> bool {
    let c = class.trim().to_ascii_lowercase();
    c == "org.qutebrowser.qutebrowser" || c == "qutebrowser"
}

/// The page (host, address) of a field in process `pid`: what the
/// accessibility tree said, else the probe's origin (its address is the
/// bare origin: a login's path rules don't match it).
pub fn or_reported(
    probe: &dyn PageProbe,
    pid: u32,
    host: Option<String>,
    url: Option<String>,
) -> (Option<String>, Option<String>) {
    if host.is_some() {
        return (host, url);
    }
    match probe.origin(pid) {
        Some(o) => (
            spectra_vault_core::browser::origin_host(&o),
            Some(format!("{o}/")),
        ),
        None => (None, None),
    }
}

/// `scheme://host[:port]` of a web page, nothing more; anything else: None.
pub fn bare_origin(s: &str) -> Option<String> {
    let rest = s.split_once("://")?.1;
    if s.lines().count() != 1 || rest.contains(['/', '?', '#', '@']) || !web_origin(s) {
        return None;
    }
    Some(s.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_only() {
        assert_eq!(
            bare_origin("https://GitHub.com").as_deref(),
            Some("https://github.com")
        );
        assert!(bare_origin("http://127.0.0.1:8080").is_some());
        assert_eq!(bare_origin("https://github.com/login"), None, "a path");
        assert_eq!(bare_origin("https://u@github.com"), None);
        assert_eq!(bare_origin("qute://settings"), None);
        assert_eq!(bare_origin("file:///etc"), None);
        assert_eq!(bare_origin("https://a.org\nhttps://b.org"), None);
        assert_eq!(bare_origin(""), None);
    }

    #[test]
    fn the_bridge_file_of_a_live_process() {
        let dir = std::env::temp_dir().join(format!("spectra-qute-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let me = std::process::id();
        std::fs::write(dir.join(me.to_string()), "https://github.com\n").unwrap();
        let b = QuteBridge {
            dir: Some(dir.clone()),
        };
        assert_eq!(b.origin(me).as_deref(), Some("https://github.com"));
        assert_eq!(b.origin(0), None);
        assert_eq!(b.origin(u32::MAX - 1), None, "no such process");
        std::fs::write(dir.join(me.to_string()), "https://github.com/login").unwrap();
        assert_eq!(b.origin(me), None, "never more than the origin");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
