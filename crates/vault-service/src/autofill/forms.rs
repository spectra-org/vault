//! Apps' sign-in forms that said which server they sign in to
//! (`fill_page`, 173): the autofill takes that server as the page of the
//! asking process's window, so the bubble offers its logins at the form's
//! fields as it does on a web page. Kept per socket peer (`SO_PEERCRED`)
//! while its connection lasts, and used only for a window of that process
//! whose class `[fill] request_classes` allows. Only the origin is kept.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use super::page::{PageProbe, bare_origin};
use crate::service::core::Core;

#[derive(Default)]
pub struct Forms {
    /// pid → (the connection that said it, the origin).
    by_pid: Mutex<HashMap<u32, (u64, String)>>,
    next: AtomicU64,
}

/// `scheme://host[:port]` of an http(s) address; anything else: None.
pub fn origin_of(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    let auth = rest.split(['/', '?', '#']).next()?;
    bare_origin(&format!("{}://{auth}", scheme.to_ascii_lowercase()))
}

impl Forms {
    /// A new connection's id.
    pub fn conn(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Process `pid` (connection `conn`) signs in to `url`; "" or an
    /// address that is no web origin clears it. Whether one is kept.
    pub fn set(&self, pid: u32, conn: u64, url: &str) -> bool {
        let mut m = self.by_pid.lock().unwrap();
        match origin_of(url) {
            Some(o) if pid > 0 => {
                m.insert(pid, (conn, o));
                true
            }
            _ => {
                if m.get(&pid).is_some_and(|(c, _)| *c == conn) {
                    m.remove(&pid);
                }
                false
            }
        }
    }

    /// Connection `conn` of `pid` closed: what it said goes.
    pub fn gone(&self, pid: u32, conn: u64) {
        self.set(pid, conn, "");
    }
}

impl PageProbe for Forms {
    fn origin(&self, pid: u32) -> Option<String> {
        self.by_pid
            .lock()
            .unwrap()
            .get(&pid)
            .map(|(_, o)| o.clone())
    }
}

impl Core {
    /// The page (host, address) of a field in window `pid` of `class`:
    /// what the accessibility tree said, else the form's server when the
    /// class may ask, else a page bridge's origin.
    pub fn page_of(
        &self,
        pid: u32,
        class: &str,
        host: Option<String>,
        url: Option<String>,
    ) -> (Option<String>, Option<String>) {
        if host.is_none() && self.cfg().fill.request_from(class) {
            let (h, u) = super::page::or_reported(&self.forms, pid, None, None);
            if h.is_some() {
                return (h, u);
            }
        }
        let page = self.fill_ports.lock().unwrap().page.clone();
        super::page::or_reported(&*page, pid, host, url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins_of_addresses() {
        assert_eq!(
            origin_of("https://Music.example.org/rest?x=1").as_deref(),
            Some("https://music.example.org")
        );
        assert_eq!(
            origin_of("http://127.0.0.1:4533").as_deref(),
            Some("http://127.0.0.1:4533")
        );
        assert_eq!(origin_of("music.example.org"), None);
        assert_eq!(origin_of("https://u:p@example.org"), None);
        assert_eq!(origin_of("file:///etc"), None);
        assert_eq!(origin_of(""), None);
    }

    #[test]
    fn kept_per_process_while_its_connection_lasts() {
        let f = Forms::default();
        let (a, b) = (f.conn(), f.conn());
        assert!(f.set(77, a, "https://music.example.org/"));
        assert_eq!(f.origin(77).as_deref(), Some("https://music.example.org"));
        assert_eq!(f.origin(78), None);
        // Another connection of the same process closing leaves it.
        f.gone(77, b);
        assert!(f.origin(77).is_some());
        // Cleared by "", then by its own connection's end.
        assert!(!f.set(77, a, ""));
        assert_eq!(f.origin(77), None);
        f.set(77, a, "https://home.example.org");
        f.gone(77, a);
        assert_eq!(f.origin(77), None);
        assert!(!f.set(0, a, "https://x.org"), "no pid, nothing kept");
    }
}
