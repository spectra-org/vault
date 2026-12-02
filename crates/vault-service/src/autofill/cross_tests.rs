//! A login picked from "Other logins…" that is not for the page (an LDAP
//! login on the site's sign-in page): asked first in the bubble, filled
//! only on that answer, optionally remembered for the page; never on a
//! forged answer. And a pick from the search fills although the field
//! lost the focus to the bubble's search for a moment (the extension
//! reports its blur and, once the keyboard is back, the field again).

use std::sync::Arc;
use std::time::Duration;

use spectra_vault_core::browser::FieldKind;
use spectra_vault_core::protocol::{ClientMsg, ServerMsg};
use spectra_vault_core::sheet::{Answer, Sheet};

use super::atspi::wire::ROLE_ENTRY;
use super::bubble_tests::focus;
use super::field::Focused;
use super::tests::{Rig, rig_with};
use crate::browser::tests::{at, extension, report};
use crate::service::Core;

/// The site's own sign-in login (matches `auth.example.com`), the LDAP
/// login of another host of the site (near, no match) and a bank's.
const ITEMS: &str = r#"[
 {"id":"1","name":"Example SSO","username":"alice","password":"pw-sso","uris":["https://example.com"]},
 {"id":"2","name":"LDAP","username":"ldap-user","password":"pw-ldap","uris":["https://ldap.example.com"]},
 {"id":"3","name":"Bank","username":"carol","password":"pw-bank","uris":["https://bank.test"]}
]"#;

const PAGE: &str = "https://auth.example.com";

async fn rig() -> Rig {
    rig_with("", "zen", Focused::default(), &[("personal", ITEMS, true)]).await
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

fn say(core: &Arc<Core>, id: u64, choice: &str) {
    core.sheet_answer(
        id,
        Answer {
            ok: !choice.is_empty(),
            choice: choice.into(),
            ..Default::default()
        },
    );
}

/// The extension's user name field on the sign-in page, the bubble on it,
/// then "Other logins…" (the bubble's search takes the keyboard: the page
/// reports the field's blur). Returns the session and the expanded sheet.
async fn expanded(
    r: &Rig,
    rx: &mut spectra_rt::sync::broadcast::Receiver<ServerMsg>,
    session: u64,
) -> u64 {
    r.core
        .browsers
        .note(session, &report("f1", PAGE, FieldKind::Username));
    r.core
        .autofill_event(focus(ROLE_ENTRY, true, Some("auth.example.com")))
        .await;
    let (id, _) = next_sheet(rx).await;
    say(&r.core, id, "other");
    let (id, sheet) = next_sheet(rx).await;
    assert!(matches!(sheet, Sheet::Autofill { expanded: true, .. }));
    r.core
        .browsers
        .note(session, &ClientMsg::BrowserBlur { at: at("f1") });
    id
}

/// The keyboard comes back to the page a moment after the bubble goes.
fn refocus_later(core: &Arc<Core>, session: u64) {
    let core = core.clone();
    spectra_rt::spawn(async move {
        spectra_rt::time::sleep(Duration::from_millis(150)).await;
        core.browsers
            .note(session, &report("f1", PAGE, FieldKind::Username));
    });
}

async fn wait_fill(fills: &Arc<std::sync::Mutex<Vec<spectra_vault_core::browser::Fill>>>) {
    for _ in 0..100 {
        if !fills.lock().unwrap().is_empty() {
            return;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
}

#[spectra_rt::test]
async fn a_pick_in_the_search_fills_once_the_field_has_the_focus_again() {
    let r = rig().await;
    let (session, fills) = extension(&r.core);
    let mut rx = r.core.sheets.subscribe();
    let id = expanded(&r, &mut rx, session).await;
    refocus_later(&r.core, session);
    say(&r.core, id, "personal:1|fill");
    wait_fill(&fills).await;
    let f = fills.lock().unwrap().clone();
    assert_eq!(f.len(), 1, "the site's login fills by the DOM");
    assert_eq!(f[0].username.as_deref(), Some("alice"));
}

#[spectra_rt::test]
async fn another_hosts_login_is_asked_first_then_filled() {
    let r = rig().await;
    let (session, fills) = extension(&r.core);
    let mut rx = r.core.sheets.subscribe();
    let id = expanded(&r, &mut rx, session).await;
    say(&r.core, id, "personal:2|fill");
    let (id, sheet) = next_sheet(&mut rx).await;
    let Sheet::Autofill {
        confirm: Some(c),
        keyboard,
        ..
    } = sheet
    else {
        panic!("no confirmation: {sheet:?}")
    };
    assert_eq!(
        (
            c.id.as_str(),
            c.name.as_str(),
            c.from.as_str(),
            c.to.as_str()
        ),
        ("personal:2", "LDAP", "ldap.example.com", "auth.example.com")
    );
    assert!(c.remember && keyboard, "Enter answers it");
    assert!(
        fills.lock().unwrap().is_empty(),
        "nothing before the answer"
    );
    refocus_later(&r.core, session);
    say(&r.core, id, "cross:personal:2");
    wait_fill(&fills).await;
    let f = fills.lock().unwrap().clone();
    assert_eq!(f.len(), 1);
    assert_eq!(
        (f[0].username.as_deref(), f[0].password.as_deref()),
        (Some("ldap-user"), Some("pw-ldap"))
    );
    assert_eq!(f[0].origin, PAGE);
    let v = r.core.vault.lock().unwrap();
    let (_, item) = v.item("personal:2").unwrap();
    assert_eq!(item.uris, ["https://ldap.example.com"], "not remembered");
}

#[spectra_rt::test]
async fn remember_adds_the_page_to_the_login() {
    let r = rig().await;
    let (session, fills) = extension(&r.core);
    let mut rx = r.core.sheets.subscribe();
    let id = expanded(&r, &mut rx, session).await;
    say(&r.core, id, "personal:2|fill");
    let (id, _) = next_sheet(&mut rx).await;
    refocus_later(&r.core, session);
    say(&r.core, id, "cross_remember:personal:2");
    wait_fill(&fills).await;
    assert_eq!(fills.lock().unwrap().len(), 1);
    for _ in 0..100 {
        let n = r
            .core
            .vault
            .lock()
            .unwrap()
            .item("personal:2")
            .map(|(_, i)| i.uris.len());
        if n == Some(2) {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    let v = r.core.vault.lock().unwrap();
    let (_, item) = v.item("personal:2").unwrap();
    assert_eq!(item.uris, ["https://ldap.example.com", PAGE]);
}

#[spectra_rt::test]
async fn no_fill_on_cancel_or_a_forged_answer() {
    let r = rig().await;
    let (session, fills) = extension(&r.core);
    let mut rx = r.core.sheets.subscribe();
    let id = expanded(&r, &mut rx, session).await;
    say(&r.core, id, "personal:3|fill");
    let (id, sheet) = next_sheet(&mut rx).await;
    assert!(matches!(
        sheet,
        Sheet::Autofill {
            confirm: Some(_),
            ..
        }
    ));
    refocus_later(&r.core, session);
    say(&r.core, id, "");
    spectra_rt::time::sleep(Duration::from_millis(400)).await;
    assert!(fills.lock().unwrap().is_empty(), "cancelled");

    // A "yes" the bubble never asked for (another login than the one asked),
    // on the field again after the focus went away.
    r.core
        .autofill_event(super::atspi::watch::Event::Blur((
            ":1.5".into(),
            "/org/a11y/atspi/accessible/9".into(),
        )))
        .await;
    let id = expanded(&r, &mut rx, session).await;
    say(&r.core, id, "personal:2|fill");
    let (id, _) = next_sheet(&mut rx).await;
    refocus_later(&r.core, session);
    say(&r.core, id, "cross:personal:3");
    spectra_rt::time::sleep(Duration::from_millis(400)).await;
    assert!(fills.lock().unwrap().is_empty(), "forged: nothing filled");
}

#[spectra_rt::test]
async fn the_fill_gate_wants_the_answer_for_a_login_not_for_the_page() {
    let r = rig().await;
    let (session, fills) = extension(&r.core);
    r.core
        .browsers
        .note(session, &report("f1", PAGE, FieldKind::Password));
    let t = crate::browser::Target {
        session,
        field: spectra_vault_core::browser::FieldReport {
            at: at("f1"),
            origin: PAGE.into(),
            path: "/".into(),
            kind: FieldKind::Password,
        },
    };
    let pw = spectra_vault_core::model::Field::Password;
    for id in ["personal:2", "personal:3"] {
        let e = r.core.browser_fill(&t, "0xabc", id, pw, false, false).await;
        assert!(
            format!("{:#}", e.unwrap_err()).contains("not for auth.example.com"),
            "{id}"
        );
    }
    assert!(fills.lock().unwrap().is_empty());
    r.core
        .browser_fill(&t, "0xabc", "personal:3", pw, false, true)
        .await
        .unwrap();
    assert_eq!(fills.lock().unwrap().len(), 1, "confirmed: filled");
}

/// Without the extension (AT-SPI's page address, typed): the same question.
#[spectra_rt::test]
async fn typed_fills_ask_too() {
    let r = rig().await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_ENTRY, true, Some("auth.example.com")))
        .await;
    let (id, _) = next_sheet(&mut rx).await;
    say(&r.core, id, "other");
    let (id, _) = next_sheet(&mut rx).await;
    say(&r.core, id, "personal:2|fill");
    let (id, sheet) = next_sheet(&mut rx).await;
    assert!(matches!(
        sheet,
        Sheet::Autofill {
            confirm: Some(_),
            ..
        }
    ));
    assert!(r.keys.0.lock().unwrap().is_empty());
    say(&r.core, id, "cross:personal:2");
    for _ in 0..100 {
        if r.keys.0.lock().unwrap().len() >= 3 {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        r.keys.0.lock().unwrap().clone(),
        ["ldap-user", "<Tab>", "pw-ldap"]
    );
}
