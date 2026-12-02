//! The bubble with one account open and another locked: the open
//! account's match shows at once with a quiet "Unlock work…" row, which
//! unlocks inline; with only a locked account holding the login, the row
//! alone. "Other logins…" opens in place. An unlock elsewhere while the
//! field has the focus brings the bubble; another layer opening (the
//! launcher) takes it down.

use spectra_vault_core::protocol::Method;
use spectra_vault_core::sheet::{Answer, Sheet};

use super::atspi::wire::ROLE_PASSWORD_TEXT;
use super::bubble_tests::focus;
use super::field::Focused;
use super::follow_tests::{answer, gone, shown};
use super::tests::{ITEMS, rig_with};
use crate::secret::Secret;

const WORK: &str = r#"[
 {"id":"9","name":"Work SSO","username":"bob@work","password":"pw-work","uris":["https://login.example.org"]}
]"#;
const HOST: Option<&str> = Some("login.example.org");

fn ids(rows: &[spectra_vault_core::model::ItemRow]) -> Vec<&str> {
    rows.iter().map(|r| r.id.as_str()).collect()
}

#[spectra_rt::test]
async fn the_open_account_matches_and_the_locked_one_is_a_row() {
    let r = rig_with(
        "",
        "zen",
        Focused::default(),
        &[("personal", ITEMS, true), ("work", WORK, false)],
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, sheet) = shown(&mut rx, 2000).await.expect("a bubble at once");
    let Sheet::Autofill {
        choices,
        unlock,
        locked,
        ..
    } = sheet
    else {
        panic!()
    };
    assert_eq!(ids(&choices), ["personal:1"]);
    assert_eq!(unlock.len(), 1);
    assert_eq!(unlock[0].name, "work");
    assert!(locked.is_empty(), "no inline unlock in the way");

    // The row: the inline unlock of that account, with the keyboard.
    answer(&r.core, id, "ask_unlock:work");
    let (id2, sheet) = shown(&mut rx, 2000).await.expect("the unlock");
    assert_eq!(id2, id, "the same bubble");
    let Sheet::Autofill {
        locked, keyboard, ..
    } = sheet
    else {
        panic!()
    };
    assert_eq!(locked, "work");
    assert!(keyboard);
    r.core.sheet_answer(
        id,
        Answer {
            ok: true,
            choice: "unlock:work".into(),
            secret: "pw-work".into(),
            method: Method::Password,
            ..Default::default()
        },
    );
    let (_, sheet) = shown(&mut rx, 3000).await.expect("the logins again");
    let Sheet::Autofill {
        choices, unlock, ..
    } = sheet
    else {
        panic!()
    };
    let mut got = ids(&choices);
    got.sort();
    assert_eq!(got, ["personal:1", "work:9"]);
    assert!(unlock.is_empty());
}

#[spectra_rt::test]
async fn only_a_locked_account_has_it_the_row_alone() {
    // Personal (with the login) locked, work open without one: before,
    // no bubble at all (an account was open and nothing matched).
    let r = rig_with(
        "",
        "zen",
        Focused::default(),
        &[("personal", ITEMS, false), ("work", "[]", true)],
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the unlock row");
    let Sheet::Autofill {
        choices,
        unlock,
        locked,
        ..
    } = sheet
    else {
        panic!()
    };
    assert!(choices.is_empty() && locked.is_empty());
    assert_eq!(unlock[0].name, "personal");
}

#[spectra_rt::test]
async fn other_logins_opens_in_place_with_everything_to_search() {
    let r = rig_with("", "zen", Focused::default(), &[("personal", ITEMS, true)]).await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the bubble");
    answer(&r.core, id, "other");
    let (id2, sheet) = shown(&mut rx, 2000).await.expect("expanded");
    assert_eq!(id2, id, "in place, not a new sheet");
    let Sheet::Autofill {
        expanded,
        keyboard,
        all,
        choices,
        ..
    } = sheet
    else {
        panic!()
    };
    assert!(expanded && keyboard, "the search needs the keyboard");
    assert_eq!(ids(&choices), ["personal:1"]);
    assert_eq!(all.len(), 3, "every login for the search");
    // A search hit for another site fills after the bubble asked.
    answer(&r.core, id, "personal:3|fill");
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the question");
    assert!(matches!(
        sheet,
        Sheet::Autofill {
            confirm: Some(_),
            ..
        }
    ));
    assert!(r.keys.0.lock().unwrap().is_empty());
    answer(&r.core, id, "cross:personal:3");
    spectra_rt::time::sleep(std::time::Duration::from_millis(600)).await;
    assert_eq!(*r.keys.0.lock().unwrap(), ["pw-other"]);
}

#[spectra_rt::test]
async fn an_unlock_elsewhere_brings_the_bubble_to_the_focused_field() {
    let r = rig_with(
        "",
        "zen",
        Focused::default(),
        &[("personal", ITEMS, false), ("work", WORK, false)],
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    // Two locked accounts: one row each, nothing to fill yet.
    let (id, sheet) = shown(&mut rx, 2000).await.expect("the rows");
    assert!(matches!(&sheet, Sheet::Autofill { unlock, .. } if unlock.len() == 2));
    // Unlocked in the app (or by the keyring at login).
    r.core
        .unlock("work", Secret::text("pw-work".into()), Method::Password)
        .await
        .unwrap();
    r.core.autofill_recheck().await;
    let (id2, sheet) = shown(&mut rx, 2000).await.expect("redrawn");
    assert_ne!(id2, id);
    let Sheet::Autofill {
        choices, unlock, ..
    } = sheet
    else {
        panic!()
    };
    assert_eq!(ids(&choices), ["work:9"]);
    assert_eq!(unlock[0].name, "personal");

    // The launcher opens: the bubble goes at once.
    r.core.autofill_layer();
    assert!(gone(&mut rx, id2, 500).await);
}
