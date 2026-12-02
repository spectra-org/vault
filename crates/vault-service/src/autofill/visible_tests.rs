//! The bubble never shows over another workspace, not even
//! with the keyboard: its
//! window's workspace not shown: hidden, in every state; back: restored.

use std::sync::{Arc, Mutex};

use spectra_vault_core::sheet::Sheet;

use super::atspi::wire::ROLE_ENTRY;
use super::bubble_tests::focus_on;
use super::field::Focused;
use super::follow_tests::{gone, shown};
use super::tests::rig_with;
use super::window::{Window, WindowProbe};

const TWO: &str = r#"[
 {"id":"1","name":"Example","username":"alice","password":"pw-ex","uris":["https://login.example.org"]},
 {"id":"2","name":"Example admin","username":"admin","password":"pw-admin","uris":["https://login.example.org"]}
]"#;

/// The focused window (None: a layer has the keyboard) and whether the
/// field's window is on a shown workspace.
struct Desk(Mutex<(Option<Window>, bool)>);

impl WindowProbe for Desk {
    fn active(&self) -> Option<Window> {
        self.0.lock().unwrap().0.clone()
    }
    fn visible(&self, address: &str) -> Option<bool> {
        Some(address == "0xabc" && self.0.lock().unwrap().1)
    }
}

fn zen() -> Window {
    Window {
        address: "0xabc".into(),
        class: "zen".into(),
        pid: 77,
        ..Default::default()
    }
}

#[spectra_rt::test]
async fn a_bubble_with_the_keyboard_hides_on_a_workspace_switch() {
    let r = rig_with("", "zen", Focused::default(), &[("personal", TWO, true)]).await;
    let desk = Arc::new(Desk(Mutex::new((Some(zen()), true))));
    r.core.fill_ports.lock().unwrap().window = desk.clone();
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, Some("login.example.org")))
        .await;
    shown(&mut rx, 2000).await.expect("the bubble");
    // The fill key's tie: the bubble takes the keyboard (search, Enter).
    assert!(r.core.autofill_key().await);
    let (id, sheet) = shown(&mut rx, 2000).await.expect("with the keyboard");
    assert!(matches!(sheet, Sheet::Autofill { keyboard: true, .. }));
    // The bubble has the keyboard: no window focused, it stays.
    *desk.0.lock().unwrap() = (None, true);
    r.core.autofill_window().await;
    assert!(!gone(&mut rx, id, 300).await, "kept while its window shows");
    // A workspace switch, still no window focused: hidden all the same.
    *desk.0.lock().unwrap() = (None, false);
    r.core.autofill_window().await;
    assert!(gone(&mut rx, id, 1000).await, "hidden on the switch");
    r.core.autofill_window().await;
    assert!(shown(&mut rx, 300).await.is_none(), "not on the other one");
    // Back to the window: restored.
    *desk.0.lock().unwrap() = (Some(zen()), true);
    r.core.autofill_window().await;
    assert!(shown(&mut rx, 2000).await.is_some(), "back with its window");
}
