//! A pick in the bubble's search, typed (no extension): the bubble had the
//! keyboard, so the field lost the focus for a moment. Zen's events when
//! the keyboard comes back (tools/vault-test/atspi.sh firefox-bubble with
//! Zen's engine): a focus on one of its own objects that is no field,
//! then the field. Typed once the field is back; the field's return opens
//! no second bubble meanwhile (on Hyprland a layer mapped under the
//! pointer can take the keyboard again).

use std::sync::Arc;
use std::time::Duration;

use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::{Answer, Sheet};

use super::atspi::watch::{Event, Focus};
use super::atspi::wire::ROLE_ENTRY;
use super::bubble_tests::focus_on;
use super::field::Focused;
use super::tests::{Rig, rig};
use crate::service::Core;

const HOST: &str = "login.example.org";

/// The field's object in the fakes (`focus_on(9, ..)`).
fn field() -> (String, String) {
    (":1.5".into(), "/org/a11y/atspi/accessible/9".into())
}

/// A focus on something that is no field (as the watcher sends it).
fn other(name: &str, n: u32) -> Event {
    Event::Focus(Box::new(Focus {
        pid: 0,
        role: 39,
        states: Vec::new(),
        password_near: false,
        host: None,
        url: None,
        extents: (0, 0, 0, 0),
        object: (name.into(), format!("/org/a11y/atspi/accessible/{n}")),
        code_like: false,
    }))
}

fn say(core: &Arc<Core>, id: u64, choice: &str) {
    core.sheet_answer(
        id,
        Answer {
            ok: true,
            choice: choice.into(),
            ..Default::default()
        },
    );
}

async fn next_sheet(rx: &mut spectra_rt::sync::broadcast::Receiver<ServerMsg>) -> (u64, Sheet) {
    spectra_rt::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Ok(ServerMsg::Sheet { id, sheet }) = rx.recv().await {
                return (id, sheet);
            }
        }
    })
    .await
    .expect("no sheet")
}

/// The bubble on the user name, "Other logins…", the search with the
/// keyboard (the field's blur, the search's focus): the expanded sheet's id.
async fn searching(r: &Rig, rx: &mut spectra_rt::sync::broadcast::Receiver<ServerMsg>) -> u64 {
    r.core
        .autofill_event(focus_on(9, ROLE_ENTRY, true, Some(HOST)))
        .await;
    let (id, _) = next_sheet(rx).await;
    say(&r.core, id, "other");
    let (id, _) = next_sheet(rx).await;
    r.core.autofill_event(Event::Blur(field())).await;
    r.core.autofill_event(other(":1.40", 3)).await;
    id
}

async fn typed(r: &Rig, parts: usize) -> Vec<String> {
    for _ in 0..150 {
        if r.keys.0.lock().unwrap().len() >= parts {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    r.keys.0.lock().unwrap().clone()
}

#[spectra_rt::test]
async fn a_search_pick_is_typed_once_zen_gives_the_field_back() {
    let r = rig("", "zen", Focused::default()).await;
    let mut rx = r.core.sheets.subscribe();
    let id = searching(&r, &mut rx).await;
    say(&r.core, id, "personal:1|fill");
    // The bubble's layer goes, the keyboard comes back to Zen.
    spectra_rt::time::sleep(Duration::from_millis(150)).await;
    r.core
        .autofill_event(Event::Blur((
            ":1.40".into(),
            "/org/a11y/atspi/accessible/3".into(),
        )))
        .await;
    r.core.autofill_event(other(":1.5", 8)).await;
    r.core
        .autofill_event(focus_on(9, ROLE_ENTRY, true, Some(HOST)))
        .await;
    assert_eq!(typed(&r, 3).await, ["alice", "<Tab>", "pw-ex"]);
    let mut again = 0;
    while let Ok(m) = rx.try_recv() {
        if matches!(m, ServerMsg::Sheet { .. }) {
            again += 1;
        }
    }
    assert_eq!(again, 0, "the field's return opened the bubble again");
}

/// The fill key while the app's focus is on something that made no target
/// (another tab's field the extension did not report, a page's view): the
/// last field is stale. Not typed after a wait for a field that is not
/// coming back: the Fill sheet takes it (false) at once.
#[spectra_rt::test]
async fn the_fill_key_on_another_object_of_the_app_leaves_a_stale_field_alone() {
    let r = rig("[autofill]\nshow = \"key\"\n", "zen", Focused::default()).await;
    r.core
        .autofill_event(focus_on(9, ROLE_ENTRY, true, Some(HOST)))
        .await;
    r.core.autofill_event(other(":1.5", 12)).await;
    let t = std::time::Instant::now();
    assert!(!r.core.autofill_key().await, "the Fill sheet's turn");
    assert!(t.elapsed() < Duration::from_millis(500), "no wait");
    assert!(r.keys.0.lock().unwrap().is_empty());
}

#[spectra_rt::test]
async fn nothing_typed_while_the_field_stays_away_and_the_log_says_what_it_saw() {
    let r = rig("", "zen", Focused::default()).await;
    let mut rx = r.core.sheets.subscribe();
    searching(&r, &mut rx).await;
    let t = r.core.autofill.lock().unwrap().last.clone().unwrap();
    let e = r
        .core
        .autofill_fill(&t, "personal:1|fill", false)
        .await
        .unwrap_err()
        .to_string();
    assert!(r.keys.0.lock().unwrap().is_empty());
    assert!(e.contains("nothing typed"), "{e}");
    assert!(e.contains("the last focus: another app"), "{e}");
    assert!(e.contains("the field: no answer"), "{e}");
}
