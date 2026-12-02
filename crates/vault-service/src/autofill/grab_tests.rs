//! The bubble never competes with a Spectra layer that has the keyboard
//! (the keyboard must not go back to the app's field under it). While such a
//! layer is open no bubble shows, whatever the app's focus does; once it
//! closes the bubble comes back only if its field still has the focus.

use spectra_vault_core::protocol::ServerMsg;

use super::atspi::watch::Event;
use super::atspi::wire::ROLE_ENTRY;
use super::bubble_tests::focus_on;
use super::field::Focused;
use super::follow_tests::{gone, shown};
use super::hypr::{Change, change};
use super::tests::rig_with;

const HOST: Option<&str> = Some("login.example.org");
const ONE: &str = r#"[
 {"id":"1","name":"Example","username":"alice","password":"pw-ex","uris":["https://login.example.org"]}
]"#;

fn field() -> Event {
    focus_on(1, ROLE_ENTRY, true, HOST)
}

fn blur() -> Event {
    Event::Blur((":1.5".into(), "/org/a11y/atspi/accessible/1".into()))
}

#[test]
fn keyboard_layers_are_told_apart() {
    assert_eq!(
        change("openlayer>>spectra-launcher"),
        Some(Change::Grab(true))
    );
    assert_eq!(
        change("closelayer>>spectra-launcher"),
        Some(Change::Grab(false))
    );
    assert_eq!(
        change("openlayer>>spectra-wallpaper-picker"),
        Some(Change::Grab(true))
    );
    assert_eq!(change("openlayer>>spectra-bar"), Some(Change::Layer));
    assert_eq!(change("closelayer>>spectra-bar"), None);
    assert_eq!(change("openlayer>>spectra-vault-autofill"), None);
}

#[spectra_rt::test]
async fn launcher_open_close_open_never_brings_the_bubble_over_it() {
    let r = rig_with(
        "[autofill]\nenable = true\n",
        "zen",
        Focused::default(),
        &[("personal", ONE, true)],
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    r.core.autofill_event(field()).await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the bubble");

    // The launcher opens: the bubble goes.
    r.core.autofill_grab(true).await;
    assert!(gone(&mut rx, id, 1000).await, "hidden under the launcher");
    // The app's focus churns while the launcher has the keyboard.
    r.core.autofill_event(blur()).await;
    r.core.autofill_event(field()).await;
    assert!(
        shown(&mut rx, 500).await.is_none(),
        "nothing over the launcher"
    );

    // Closed, the field still focused: the bubble comes back.
    r.core.autofill_grab(false).await;
    let (id, _) = shown(&mut rx, 2000).await.expect("back with its field");

    // Opened again: hidden again, and it stays hidden through the churn.
    r.core.autofill_grab(true).await;
    assert!(gone(&mut rx, id, 1000).await, "hidden the second time");
    r.core.autofill_event(blur()).await;
    r.core.autofill_event(field()).await;
    r.core.autofill_window().await;
    r.core.autofill_recheck().await;
    assert!(shown(&mut rx, 500).await.is_none(), "still nothing over it");
    // The fill key does nothing while the launcher has the keyboard.
    assert!(r.core.autofill_key().await);
    assert!(r.keys.0.lock().unwrap().is_empty(), "nothing typed");
    assert!(
        !matches!(rx.try_recv(), Ok(ServerMsg::Sheet { .. })),
        "no sheet"
    );

    // The field lost the focus meanwhile: closing brings nothing back.
    r.core.autofill_event(blur()).await;
    r.core.autofill_grab(false).await;
    assert!(shown(&mut rx, 500).await.is_none(), "no field, no bubble");
}
