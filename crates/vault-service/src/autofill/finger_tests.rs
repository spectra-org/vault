//! The bubble's inline unlock with the finger (FV2, decision 171): while a
//! key is held the service runs the reader beside the bubble and opens the
//! account on its own match (the logins follow); the bubble's word alone
//! opens nothing; without a held key it says so and reads nothing; off by
//! default.

use std::sync::Arc;

use spectra_vault_core::protocol::Method;
use spectra_vault_core::sheet::{Answer, FingerState, Sheet};

use super::atspi::wire::ROLE_PASSWORD_TEXT;
use super::bubble_tests::focus;
use super::field::Focused;
use super::follow_tests::{gone, shown};
use super::tests::{ITEMS, rig_reader, rig_with};
use crate::fingerprint::Event;
use crate::fingerprint::driven::Driven;

const ON: &str = "[unlock.fingerprint]\nenable = true\n";
const HOST: Option<&str> = Some("login.example.org");

fn finger(s: &Sheet) -> Option<FingerState> {
    match s {
        Sheet::Autofill { finger, .. } => finger.as_ref().map(|f| f.state),
        _ => None,
    }
}

fn locked(s: &Sheet) -> &str {
    match s {
        Sheet::Autofill { locked, .. } => locked,
        _ => "",
    }
}

#[spectra_rt::test]
async fn a_finger_opens_the_inline_unlock() {
    let reader = Arc::new(Driven::default());
    let r = rig_reader(
        ON,
        "zen",
        Focused::default(),
        &[("personal", ITEMS, true)],
        reader.clone(),
    )
    .await;
    // Opened with the master password, then locked: the key is held.
    r.core.lock(None, "test");
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, s) = shown(&mut rx, 2000).await.expect("the inline unlock");
    assert_eq!(locked(&s), "personal");
    assert_eq!(finger(&s), Some(FingerState::Waiting));
    assert!(reader.started(1).await, "the reader runs beside the bubble");

    // The bubble's word alone opens nothing.
    r.core.sheet_answer(
        id,
        Answer {
            ok: true,
            choice: "unlock:personal".into(),
            method: Method::Fingerprint,
            ..Default::default()
        },
    );
    let (_, s) = shown(&mut rx, 2000).await.expect("asked again");
    assert_eq!(locked(&s), "personal");
    assert!(!r.core.vault.lock().unwrap().is_open("personal"));
    assert_eq!(*reader.runs.lock().unwrap(), 1, "the same run goes on");

    reader.send(Event::NoMatch);
    let (_, s) = shown(&mut rx, 2000).await.expect("the no-match");
    let Sheet::Autofill {
        finger: Some(f), ..
    } = &s
    else {
        panic!("{s:?}")
    };
    assert_eq!((f.state, f.tries_left), (FingerState::NoMatch, 2));

    reader.send(Event::Matched);
    let (_, s) = shown(&mut rx, 2000).await.expect("the logins");
    let Sheet::Autofill {
        choices,
        locked,
        finger,
        ..
    } = &s
    else {
        panic!()
    };
    assert!(locked.is_empty() && finger.is_none(), "{s:?}");
    assert_eq!(choices[0].id, "personal:1");
    assert!(r.core.vault.lock().unwrap().is_open("personal"));
    assert!(reader.ended(1).await, "the reader was released");
}

#[spectra_rt::test]
async fn the_reader_stops_with_the_bubble() {
    let reader = Arc::new(Driven::default());
    let r = rig_reader(
        ON,
        "zen",
        Focused::default(),
        &[("personal", ITEMS, true)],
        reader.clone(),
    )
    .await;
    r.core.lock(None, "test");
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the inline unlock");
    assert!(reader.started(1).await);
    r.core.autofill_hide();
    assert!(gone(&mut rx, id, 500).await);
    assert!(reader.ended(1).await, "no claim outlives the bubble");
}

#[spectra_rt::test]
async fn no_key_held_says_so_and_reads_nothing() {
    let reader = Arc::new(Driven::default());
    let r = rig_reader(
        ON,
        "zen",
        Focused::default(),
        &[("personal", ITEMS, false)],
        reader.clone(),
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (_, s) = shown(&mut rx, 2000).await.expect("the inline unlock");
    assert_eq!(locked(&s), "personal");
    assert_eq!(finger(&s), Some(FingerState::NeedsUnlock));
    spectra_rt::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(*reader.runs.lock().unwrap(), 0);

    // Off (the default): no finger at all.
    let r = rig_with("", "zen", Focused::default(), &[("personal", ITEMS, false)]).await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (_, s) = shown(&mut rx, 2000).await.expect("the inline unlock");
    assert!(matches!(&s, Sheet::Autofill { finger: None, .. }), "{s:?}");
}
