//! The autofill bubble (AF1) on `Core` with fakes: focus events as the
//! watcher sends them (the user's probe lines: a browser's username
//! `entry` with a password field nearby, the `password text` field, the
//! page host), the bubble sheet with its place and logins, a click
//! (typed after the focus check), the code step, nothing for a search box
//! or a window without logins, the blur.

use std::time::Duration;

use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::Sheet;

use super::atspi::watch::{Event, Focus};
use super::atspi::wire::{ROLE_ENTRY, ROLE_PASSWORD_TEXT, STATE_EDITABLE, STATE_FOCUSED};
use super::field::Focused;
use super::tests::{answer, rig, rig_with};

fn states() -> Vec<u32> {
    vec![(1 << STATE_EDITABLE) | (1 << STATE_FOCUSED), 0]
}

pub(crate) fn focus(role: u32, near: bool, host: Option<&str>) -> Event {
    focus_on(9, role, near, host)
}

/// A focus on object `n` of the app.
pub(crate) fn focus_on(n: u32, role: u32, near: bool, host: Option<&str>) -> Event {
    Event::Focus(Box::new(Focus {
        pid: 77,
        role,
        states: states(),
        password_near: near,
        host: host.map(Into::into),
        url: host.map(|h| format!("https://{h}/login")),
        extents: (100, 200, 300, 36),
        object: (":1.5".into(), format!("/org/a11y/atspi/accessible/{n}")),
        code_like: false,
    }))
}

#[spectra_rt::test]
async fn username_field_bubble_fills_user_tab_password_then_the_code_step() {
    let r = rig("", "zen", Focused::default()).await;
    let a = answer(&r.core, "personal:1|fill");
    r.core
        .autofill_event(focus(ROLE_ENTRY, true, Some("login.example.org")))
        .await;
    let sheet = a.await.unwrap();
    let Sheet::Autofill {
        x,
        y,
        w,
        h,
        field,
        choices,
        host,
        keyboard,
        ..
    } = sheet
    else {
        panic!("not the bubble: {sheet:?}");
    };
    assert_eq!(
        (x, y, w, h),
        (100, 200, 300, 36),
        "window at (0, 0) + extents"
    );
    assert_eq!(field, "username");
    assert_eq!(host, "login.example.org");
    assert!(!keyboard);
    assert_eq!(choices.len(), 1, "only the matching login, no fallback");
    assert_eq!(choices[0].id, "personal:1");
    for _ in 0..100 {
        if !r.keys.0.lock().unwrap().is_empty() {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    spectra_rt::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(*r.keys.0.lock().unwrap(), ["alice", "<Tab>", "pw-ex"]);

    // The code step: the next one-line field in that window (no password
    // near) offers the code of the item just filled; but the fake item
    // has no code: no bubble.
    let mut rx = r.core.sheets.subscribe();
    r.core.autofill_event(focus(ROLE_ENTRY, false, None)).await;
    spectra_rt::time::sleep(Duration::from_millis(100)).await;
    assert!(
        !matches!(rx.try_recv(), Ok(ServerMsg::Sheet { .. })),
        "no code, no bubble"
    );
}

#[spectra_rt::test]
async fn password_field_fills_the_password_only() {
    let r = rig("", "zen", Focused::default()).await;
    let a = answer(&r.core, "personal:1|fill");
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, Some("login.example.org")))
        .await;
    let Sheet::Autofill { field, .. } = a.await.unwrap() else {
        panic!()
    };
    assert_eq!(field, "password");
    spectra_rt::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(*r.keys.0.lock().unwrap(), ["pw-ex"]);
}

#[spectra_rt::test]
async fn nothing_for_a_search_box_another_window_or_no_logins() {
    let r = rig(
        "[autofill]\nothers = false\n",
        "org.gnome.Forge",
        Focused::default(),
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    // A one-line field with no password near: a search box.
    r.core.autofill_event(focus(ROLE_ENTRY, false, None)).await;
    // A page no login is for.
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, Some("nowhere.test")))
        .await;
    // Another process than the focused window's.
    let mut other = focus(ROLE_PASSWORD_TEXT, true, None);
    if let Event::Focus(f) = &mut other {
        f.pid = 4;
    }
    r.core.autofill_event(other).await;
    spectra_rt::time::sleep(Duration::from_millis(100)).await;
    assert!(!matches!(rx.try_recv(), Ok(ServerMsg::Sheet { .. })));

    // The app's own login by its class (app://org.gnome.Forge): shown, and
    // a blur takes it down.
    let a = answer(&r.core, "");
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, None))
        .await;
    let Sheet::Autofill { choices, .. } = a.await.unwrap() else {
        panic!()
    };
    assert_eq!(choices[0].name, "Forge");
}

#[spectra_rt::test]
async fn show_key_waits_for_the_key_and_the_blur_hides() {
    // Two equal logins: the key opens the bubble (one would fill at once).
    let two = r#"[
 {"id":"1","name":"Example","username":"alice","password":"pw-ex","uris":["https://login.example.org"]},
 {"id":"2","name":"Example admin","username":"admin","password":"pw-admin","uris":["https://login.example.org"]}
]"#;
    let r = rig_with(
        "[autofill]\nshow = \"key\"\n",
        "zen",
        Focused::default(),
        &[("personal", two, true)],
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, Some("login.example.org")))
        .await;
    spectra_rt::time::sleep(Duration::from_millis(100)).await;
    assert!(
        !matches!(rx.try_recv(), Ok(ServerMsg::Sheet { .. })),
        "only on the key"
    );
    // The key: the bubble with the keyboard (no sheets client answers here).
    assert!(r.core.autofill_key().await);
    let id = loop {
        if let Ok(ServerMsg::Sheet {
            id,
            sheet: Sheet::Autofill { keyboard, .. },
        }) = rx.recv().await
        {
            assert!(keyboard);
            break id;
        }
    };
    // With the keyboard the app's field loses the focus to the bubble: it
    // stays; Esc (a dismiss) ends it.
    let blur = || Event::Blur((":1.5".into(), "/org/a11y/atspi/accessible/9".into()));
    r.core.autofill_event(blur()).await;
    let gone = |rx: &mut spectra_rt::sync::broadcast::Receiver<ServerMsg>, id: u64| {
        let mut rx = rx.resubscribe();
        async move {
            spectra_rt::time::timeout(Duration::from_millis(800), async {
                loop {
                    if let Ok(ServerMsg::SheetGone { id: g }) = rx.recv().await
                        && g == id
                    {
                        return;
                    }
                }
            })
            .await
            .is_ok()
        }
    };
    assert!(
        !gone(&mut rx, id).await,
        "a keyboard bubble stays on the blur"
    );
    let wait = gone(&mut rx, id);
    r.core
        .sheet_answer(id, spectra_vault_core::sheet::Answer::default());
    assert!(wait.await, "Esc ends it");

    // A bubble shown on focus (no keyboard) goes with the blur.
    let r = rig("", "zen", Focused::default()).await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, Some("login.example.org")))
        .await;
    let id = loop {
        if let Ok(ServerMsg::Sheet { id, .. }) = rx.recv().await {
            break id;
        }
    };
    let wait = gone(&mut rx, id);
    r.core.autofill_event(blur()).await;
    assert!(wait.await, "the blur hides it");
}
