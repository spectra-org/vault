//! qutebrowser with its bridge: the bubble's pick goes into the page by
//! its DOM (the bridge's fill), never typed; a login for another site is
//! refused; without a fill socket it is typed as before.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::atspi::wire::ROLE_ENTRY;
use super::bubble_tests::focus;
use super::field::Focused;
use super::page::{PageFill, PageProbe};
use super::tests::{answer, rig};

const QUTE: &str = "org.qutebrowser.qutebrowser";

/// What a fill carried: origin, user name, password.
type Got = (String, Option<String>, Option<String>);

/// A bridge at `origin` that fills (keeps what it got) or has no socket.
struct Bridge {
    origin: String,
    socket: bool,
    got: Mutex<Vec<Got>>,
}

impl PageProbe for Bridge {
    fn origin(&self, _pid: u32) -> Option<String> {
        Some(self.origin.clone())
    }
    fn fill(&self, _pid: u32, f: &PageFill) -> Option<anyhow::Result<()>> {
        if !self.socket {
            return None;
        }
        self.got
            .lock()
            .unwrap()
            .push((f.origin.clone(), f.username.clone(), f.password.clone()));
        Some(Ok(()))
    }
}

async fn pick(socket: bool, choice: &'static str) -> (Arc<Bridge>, Vec<String>) {
    let r = rig("", QUTE, Focused::default()).await;
    let bridge = Arc::new(Bridge {
        origin: "https://login.example.org".into(),
        socket,
        got: Mutex::default(),
    });
    r.core.fill_ports.lock().unwrap().page = bridge.clone();
    let a = answer(&r.core, choice);
    r.core.autofill_event(focus(ROLE_ENTRY, true, None)).await;
    a.await.unwrap();
    spectra_rt::time::sleep(Duration::from_millis(500)).await;
    let keys = r.keys.0.lock().unwrap().clone();
    (bridge, keys)
}

#[spectra_rt::test]
async fn the_pick_fills_by_the_bridge_not_by_keys() {
    let (b, keys) = pick(true, "personal:1|fill").await;
    assert!(keys.is_empty(), "typed: {keys:?}");
    let got = b.got.lock().unwrap().clone();
    assert_eq!(
        got,
        [(
            "https://login.example.org".to_string(),
            Some("alice".to_string()),
            Some("pw-ex".to_string())
        )]
    );
}

#[spectra_rt::test]
async fn a_login_for_another_site_is_refused() {
    let (b, keys) = pick(true, "personal:3|fill").await;
    assert!(keys.is_empty());
    assert!(b.got.lock().unwrap().is_empty());
}

#[spectra_rt::test]
async fn without_a_fill_socket_it_is_typed() {
    let (b, keys) = pick(false, "personal:1|fill").await;
    assert_eq!(keys, ["alice", "<Tab>", "pw-ex"]);
    assert!(b.got.lock().unwrap().is_empty());
}
