//! Without a reader or an enrolled finger the sheets say nothing about a
//! finger: no note, no "no fingerprint reader" line.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use spectra_vault_core::protocol::Method;
use spectra_vault_core::sheet::{Answer, FingerState};

use super::driven::Driven;
use super::flow_tests::{ON, core, next_unlock};
use super::reader::Event;
use crate::secret::Secret;

#[spectra_rt::test]
async fn no_reader_means_no_finger_on_the_sheet() {
    let r = Arc::new(Driven::default());
    r.gone.store(true, Ordering::SeqCst);
    let c = core(ON, r.clone(), false).await;
    let mut rx = c.sheets.subscribe();
    let mut seen = Vec::new();
    let c2 = c.clone();
    let t = spectra_rt::spawn(async move { c2.unlock_with_sheet(Some("personal"), "test").await });
    let (id, f) = next_unlock(&mut rx, &mut seen).await;
    assert_eq!(f, None, "no note about a finger that cannot be there");
    assert_eq!(*r.runs.lock().unwrap(), 0);
    c.sheet_answer(id, Answer::default());
    assert!(t.await.unwrap().is_err(), "cancelled");
}

#[spectra_rt::test]
async fn a_reader_that_turns_out_missing_is_silent_but_a_busy_one_says_so() {
    for (hint, want) in [
        ("no_reader", None),
        ("no_fingers", None),
        ("no_service", None),
        ("busy", Some(FingerState::Unavailable)),
    ] {
        let r = Arc::new(Driven::default());
        let c = core(ON, r.clone(), false).await;
        c.unlock("personal", Secret::text("pw-a".into()), Method::Password)
            .await
            .unwrap();
        c.lock(None, "test");
        let mut rx = c.sheets.subscribe();
        let mut seen = Vec::new();
        let c2 = c.clone();
        let t =
            spectra_rt::spawn(async move { c2.unlock_with_sheet(Some("personal"), "test").await });
        let (id, f) = next_unlock(&mut rx, &mut seen).await;
        assert_eq!(f, Some(FingerState::Waiting));
        r.send(Event::Unavailable(hint));
        assert_eq!(next_unlock(&mut rx, &mut seen).await.1, want, "{hint}");
        c.sheet_answer(id, Answer::default());
        let _ = t.await;
    }
}
