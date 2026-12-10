//! `fill_request` (VS1) on `Core` with fakes: who may ask, the sheet it
//! opens, the unlock first, the typing, the rate limit. No Hyprland, no
//! wtype: the fake window has pid 77 and address 0xabc.

use spectra_rt::time::Instant;

use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::{Answer, Sheet};

use super::{GAP, Requests, asked_by};
use crate::autofill::field::Focused;
use crate::autofill::tests::{ITEMS, answer, rig, rig_with};

const QS: &str = "spectra-calendar";
const URL: &str = "https://login.example.org/index.php?x=1";

#[spectra_rt::test]
async fn the_sheet_opens_searched_and_types_user_tab_password() {
    // `[type] enable` is off (the default): a request types anyway.
    let r = rig("[type]\ndelay_ms = 100\n", QS, Focused::default()).await;
    let sheet = answer(&r.core, "personal:1|type");
    let note = r
        .core
        .fill_request(Some(77), QS, URL, "Music")
        .await
        .unwrap();
    let Sheet::WhichLogin {
        app,
        host,
        query,
        request,
        password_field,
        choices,
    } = sheet.await.unwrap()
    else {
        panic!("WL1")
    };
    assert_eq!(
        (app.as_str(), host.as_str()),
        ("Music", "login.example.org")
    );
    assert_eq!(query, "login.example.org", "pre-searched by the server");
    assert!(request && !password_field);
    assert_eq!(choices[0].id, "personal:1");
    assert!(choices[0].matched);
    assert_eq!(*r.keys.0.lock().unwrap(), ["alice", "<Tab>", "pw-ex"]);
    assert_eq!(note, "Filled into Music");
    assert!(r.clip.text.lock().unwrap().is_none(), "nothing copied");
}

#[spectra_rt::test]
async fn no_matching_login_opens_unsearched_and_enter_is_never_pressed() {
    let r = rig(
        "[type]\nenable = true\nenter = true\ndelay_ms = 100\n",
        QS,
        Focused::default(),
    )
    .await;
    let sheet = answer(&r.core, "personal:3|type");
    r.core
        .fill_request(Some(77), QS, "https://music.example.com", "")
        .await
        .unwrap();
    let Sheet::WhichLogin { query, app, .. } = sheet.await.unwrap() else {
        panic!("WL1")
    };
    assert_eq!(query, "", "every login when none matches");
    assert_eq!(app, "Calendar", "no name: from the class");
    assert_eq!(*r.keys.0.lock().unwrap(), ["carol", "<Tab>", "pw-other"]);
}

#[spectra_rt::test]
async fn only_the_focused_window_of_a_listed_class_from_its_own_process() {
    // A class not in `[fill] request_classes`.
    let r = rig("", "firefox", Focused::default()).await;
    let mut rx = r.core.sheets.subscribe();
    assert!(
        r.core
            .fill_request(Some(77), "firefox", URL, "")
            .await
            .is_err()
    );
    // A listed class, but another window has the focus.
    assert!(r.core.fill_request(Some(77), QS, URL, "").await.is_err());

    let r2 = rig("", QS, Focused::default()).await;
    let mut rx2 = r2.core.sheets.subscribe();
    // Another process (no parent of it is pid 77 either), or none known.
    let e = r2
        .core
        .fill_request(Some(u32::MAX - 1), QS, URL, "")
        .await
        .unwrap_err();
    assert!(e.to_string().contains("focus"), "{e}");
    spectra_rt::time::sleep(GAP).await;
    assert!(r2.core.fill_request(None, QS, URL, "").await.is_err());
    spectra_rt::time::sleep(GAP).await;
    // Not a web address.
    assert!(
        r2.core
            .fill_request(Some(77), QS, "music", "")
            .await
            .is_err()
    );
    // Off.
    let r3 = rig("[fill]\nrequest = false\n", QS, Focused::default()).await;
    assert!(r3.core.fill_request(Some(77), QS, URL, "").await.is_err());

    assert!(
        rx.try_recv().is_err() && rx2.try_recv().is_err(),
        "no sheet"
    );
    assert!(r.keys.0.lock().unwrap().is_empty() && r2.keys.0.lock().unwrap().is_empty());
}

#[spectra_rt::test]
async fn locked_unlocks_in_the_vaults_sheet_first() {
    let r = rig_with(
        "[type]\ndelay_ms = 100\n",
        QS,
        Focused::default(),
        &[("personal", ITEMS, false)],
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    let core = r.core.clone();
    let asked = spectra_rt::spawn(async move {
        let mut kinds = Vec::new();
        while let Ok(m) = rx.recv().await {
            let ServerMsg::Sheet { id, sheet } = m else {
                continue;
            };
            let a = match &sheet {
                Sheet::Unlock { .. } => Answer {
                    ok: true,
                    secret: "pw-a".into(),
                    ..Default::default()
                },
                _ => Answer {
                    ok: true,
                    choice: "personal:1|type".into(),
                    ..Default::default()
                },
            };
            let last = matches!(sheet, Sheet::WhichLogin { .. });
            kinds.push(if last { "fill" } else { "unlock" });
            core.sheet_answer(id, a);
            if last {
                return kinds;
            }
        }
        kinds
    });
    r.core
        .fill_request(Some(77), QS, URL, "Music")
        .await
        .unwrap();
    assert_eq!(asked.await.unwrap(), ["unlock", "fill"]);
    assert_eq!(*r.keys.0.lock().unwrap(), ["alice", "<Tab>", "pw-ex"]);
}

#[spectra_rt::test]
async fn cancelled_types_nothing() {
    let r = rig("", QS, Focused::default()).await;
    let _sheet = answer(&r.core, "");
    let e = r
        .core
        .fill_request(Some(77), QS, URL, "")
        .await
        .unwrap_err();
    assert_eq!(e.to_string(), "cancelled");
    assert!(r.keys.0.lock().unwrap().is_empty());
}

#[test]
fn one_at_a_time_and_not_too_often() {
    let q = Requests::default();
    let t = Instant::now();
    let running = q.begin(t).unwrap();
    assert!(q.begin(t + GAP * 2).is_err(), "busy");
    drop(running);
    assert!(q.begin(t + GAP / 2).is_err(), "too soon");
    assert!(q.begin(t + GAP).is_ok());
}

#[test]
fn the_window_s_own_process_or_its_child() {
    let parent = |p: u32| (p == 500).then_some(77);
    assert!(asked_by(77, Some(77), parent));
    assert!(asked_by(77, Some(500), parent), "a CLI the app ran");
    assert!(!asked_by(77, Some(501), parent));
    assert!(!asked_by(77, None, parent));
    assert!(!asked_by(0, Some(0), parent), "no pid known");
}

/// The fill key at an app form's field: the server the form told
/// (`fill_page`) is the page, for a class that may ask only.
#[spectra_rt::test]
async fn a_forms_told_server_is_the_page_of_its_window() {
    use crate::autofill::field::FieldKind;
    let field = Focused {
        kind: FieldKind::Password,
        host: None,
        url: None,
    };
    let r = rig("", QS, field.clone()).await;
    let conn = r.core.forms.conn();
    assert!(r.core.forms.set(77, conn, URL));
    let sheet = answer(&r.core, "");
    let _ = r.core.fill().await;
    let Sheet::WhichLogin { host, .. } = sheet.await.unwrap() else {
        panic!("WL1")
    };
    assert_eq!(host, "login.example.org");
    assert_eq!(
        r.core.page_of(77, QS, None, None).0.as_deref(),
        Some("login.example.org")
    );
    // Another class, or the connection gone: no page from the form.
    assert_eq!(r.core.page_of(77, "firefox", None, None).0, None);
    r.core.forms.gone(77, conn);
    assert_eq!(r.core.page_of(77, QS, None, None).0, None);
}
