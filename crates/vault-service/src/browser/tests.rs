//! The extension's side on `Core` with fakes (115): AT-SPI's focus plus
//! the extension's report give the bubble its frame origin and kind; the
//! fill goes to the extension, never the keyboard; the limits (another
//! field, another window, a login for another site, a session without a
//! field); caught sign-ins: new, changed, the same, while sharing, never.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use spectra_rt::sync::mpsc;
use spectra_vault_core::browser::{FieldKind, FieldRef, FieldReport, Fill, Submitted};
use spectra_vault_core::protocol::{ClientMsg, ServerMsg};
use spectra_vault_core::sheet::Sheet;

use crate::autofill::atspi::wire::{ROLE_ENTRY, ROLE_PASSWORD_TEXT};
use crate::autofill::bubble_tests::focus;
use crate::autofill::field::Focused;
use crate::autofill::tests::{Rig, answer, rig};
use crate::service::Core;

pub(crate) fn at(field: &str) -> FieldRef {
    FieldRef {
        tab: 3,
        frame: 0,
        field: field.into(),
    }
}

pub(crate) fn report(field: &str, origin: &str, kind: FieldKind) -> ClientMsg {
    ClientMsg::BrowserFocus {
        field: FieldReport {
            at: at(field),
            origin: origin.into(),
            path: "/login".into(),
            kind,
        },
    }
}

/// A connected extension in the rig's browser (pid 77) that fills what it
/// is sent (answers ok) and keeps the fills.
pub(crate) fn extension(core: &Arc<Core>) -> (u64, Arc<Mutex<Vec<Fill>>>) {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let id = core.browsers.open(77, tx);
    let got = Arc::new(Mutex::new(Vec::new()));
    let (core, keep) = (core.clone(), got.clone());
    spectra_rt::spawn(async move {
        while let Some(m) = rx.recv().await {
            if let ServerMsg::BrowserFill { req, fill } = m {
                keep.lock().unwrap().push(fill);
                core.browsers.note(
                    id,
                    &ClientMsg::BrowserFilled {
                        req,
                        ok: true,
                        error: String::new(),
                    },
                );
            }
        }
    });
    (id, got)
}

async fn settle(r: &Rig, fills: &Arc<Mutex<Vec<Fill>>>) {
    for _ in 0..100 {
        if !fills.lock().unwrap().is_empty() || !r.keys.0.lock().unwrap().is_empty() {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
}

/// No sheet goes out within a while.
async fn no_sheet(core: &Arc<Core>, run: impl std::future::Future<Output = ()>) {
    let mut rx = core.sheets.subscribe();
    run.await;
    let got = spectra_rt::time::timeout(Duration::from_millis(500), async {
        loop {
            if let Ok(ServerMsg::Sheet { sheet, .. }) = rx.recv().await {
                return sheet;
            }
        }
    })
    .await;
    assert!(got.is_err(), "a sheet went out: {got:?}");
}

#[spectra_rt::test]
async fn the_bubble_uses_the_frame_origin_and_fills_by_dom() {
    let r = rig("", "zen", Focused::default()).await;
    let (id, fills) = extension(&r.core);
    r.core.browsers.note(
        id,
        &report("f1", "https://login.example.org", FieldKind::Username),
    );
    let a = answer(&r.core, "personal:1|fill");
    // AT-SPI saw another host (the top document); the frame's counts.
    r.core
        .autofill_event(focus(ROLE_ENTRY, false, Some("elsewhere.test")))
        .await;
    let Sheet::Autofill {
        host,
        field,
        choices,
        ..
    } = a.await.unwrap()
    else {
        panic!("not the bubble")
    };
    assert_eq!(
        (host.as_str(), field.as_str()),
        ("login.example.org", "username")
    );
    assert_eq!(choices[0].id, "personal:1");
    settle(&r, &fills).await;
    let f = fills.lock().unwrap().clone();
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].at, at("f1"));
    assert_eq!(f[0].origin, "https://login.example.org");
    assert_eq!(f[0].username.as_deref(), Some("alice"));
    assert_eq!(f[0].password.as_deref(), Some("pw-ex"));
    assert!(r.keys.0.lock().unwrap().is_empty(), "nothing typed");
}

#[spectra_rt::test]
async fn a_foreign_frame_gets_no_bubble() {
    let r = rig("", "zen", Focused::default()).await;
    let (id, _) = extension(&r.core);
    r.core.browsers.note(
        id,
        &report("f1", "https://ads.evil.test", FieldKind::Password),
    );
    let core = r.core.clone();
    no_sheet(&r.core, async move {
        core.autofill_event(focus(ROLE_PASSWORD_TEXT, false, Some("login.example.org")))
            .await
    })
    .await;
}

#[spectra_rt::test]
async fn no_login_field_in_the_page_means_no_bubble() {
    // The address bar: AT-SPI sees an entry outside any page, the page
    // reports nothing. (Inside a page AT-SPI's login field stands then:
    // autofill/zen_tests.rs.)
    let r = rig("", "zen", Focused::default()).await;
    let _ = extension(&r.core);
    let core = r.core.clone();
    no_sheet(&r.core, async move {
        core.autofill_event(focus(ROLE_ENTRY, true, None)).await
    })
    .await;
}

#[spectra_rt::test]
async fn the_report_may_come_after_atspi() {
    let r = rig("", "zen", Focused::default()).await;
    let (id, _) = extension(&r.core);
    let a = answer(&r.core, "");
    let core = r.core.clone();
    spectra_rt::spawn(async move {
        spectra_rt::time::sleep(Duration::from_millis(80)).await;
        core.browsers.note(
            id,
            &report("f2", "https://login.example.org", FieldKind::Password),
        );
    });
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, false, None))
        .await;
    let Sheet::Autofill { host, field, .. } = a.await.unwrap() else {
        panic!("not the bubble")
    };
    assert_eq!(
        (host.as_str(), field.as_str()),
        ("login.example.org", "password")
    );
}

#[spectra_rt::test]
async fn fills_only_the_field_still_focused_and_a_login_for_its_site() {
    let r = rig("", "zen", Focused::default()).await;
    let (id, fills) = extension(&r.core);
    let t = crate::browser::Target {
        session: id,
        field: FieldReport {
            at: at("f1"),
            origin: "https://login.example.org".into(),
            path: "/".into(),
            kind: FieldKind::Password,
        },
    };
    let field = spectra_vault_core::model::Field::Password;
    // Not focused (no report): refused.
    let e = r
        .core
        .browser_fill(&t, "0xabc", "personal:1", field, false, false)
        .await;
    assert!(e.is_err());
    r.core.browsers.note(
        id,
        &report("f1", "https://login.example.org", FieldKind::Password),
    );
    // Another window has the focus: refused.
    assert!(
        r.core
            .browser_fill(&t, "0xdef", "personal:1", field, false, false)
            .await
            .is_err()
    );
    // A login for another site: refused.
    let e = r
        .core
        .browser_fill(&t, "0xabc", "personal:3", field, false, false)
        .await;
    assert!(format!("{:#}", e.unwrap_err()).contains("not for login.example.org"));
    assert!(fills.lock().unwrap().is_empty());
    r.core
        .browser_fill(&t, "0xabc", "personal:1", field, false, false)
        .await
        .unwrap();
    let f = fills.lock().unwrap().clone();
    assert_eq!(
        (f.len(), f[0].username.clone()),
        (1, None),
        "a password field: the password only"
    );
    // Blurred: refused again.
    r.core
        .browsers
        .note(id, &ClientMsg::BrowserBlur { at: at("f1") });
    assert!(
        r.core
            .browser_fill(&t, "0xabc", "personal:1", field, false, false)
            .await
            .is_err()
    );
}

fn caught(username: &str, password: &str) -> Submitted {
    Submitted {
        tab: 3,
        frame: 0,
        origin: "https://login.example.org".into(),
        path: "/login".into(),
        username: username.into(),
        password: password.into(),
    }
}

#[spectra_rt::test]
async fn a_new_login_is_saved_only_on_the_click() {
    let r = rig("", "zen", Focused::default()).await;
    let (id, _) = extension(&r.core);
    let a = answer(&r.core, "save:personal");
    r.core.browser_submit(id, caught("dave", "new-pw")).await;
    let Sheet::SaveLogin {
        host,
        username,
        update,
        accounts,
        ..
    } = a.await.unwrap()
    else {
        panic!("not SV1")
    };
    assert_eq!(
        (host.as_str(), username.as_str(), update.as_str()),
        ("login.example.org", "dave", "")
    );
    assert_eq!(accounts, ["personal"]);
    let v = r.core.vault.lock().unwrap();
    let rows = v.search("dave", "", false, 10);
    assert_eq!(rows.len(), 1, "saved");
    assert_eq!(rows[0].name, "login.example.org");
}

#[spectra_rt::test]
async fn not_now_saves_nothing() {
    let r = rig("", "zen", Focused::default()).await;
    let (id, _) = extension(&r.core);
    let a = answer(&r.core, "");
    r.core.browser_submit(id, caught("dave", "new-pw")).await;
    a.await.unwrap();
    assert!(
        r.core
            .vault
            .lock()
            .unwrap()
            .search("dave", "", false, 10)
            .is_empty()
    );
}

#[spectra_rt::test]
async fn a_changed_password_updates_the_login() {
    let r = rig("", "zen", Focused::default()).await;
    let (id, _) = extension(&r.core);
    let a = answer(&r.core, "update");
    r.core.browser_submit(id, caught("Alice", "pw-new")).await;
    let Sheet::SaveLogin { update, item, .. } = a.await.unwrap() else {
        panic!("not SV1")
    };
    assert_eq!((update.as_str(), item.as_str()), ("personal:1", "Example"));
    let v = r.core.vault.lock().unwrap();
    assert_eq!(
        v.secret("personal:1", spectra_vault_core::model::Field::Password)
            .unwrap()
            .expose(),
        "pw-new"
    );
}

#[spectra_rt::test]
async fn known_shared_or_never_offers_nothing() {
    let r = rig("", "zen", Focused::default()).await;
    let (id, _) = extension(&r.core);
    let core = r.core.clone();
    no_sheet(&r.core, async move {
        core.browser_submit(id, caught("alice", "pw-ex")).await
    })
    .await;
    r.core
        .sharing
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let core = r.core.clone();
    no_sheet(&r.core, async move {
        core.browser_submit(id, caught("erin", "pw-1")).await
    })
    .await;
    r.core
        .sharing
        .store(false, std::sync::atomic::Ordering::Relaxed);
    let a = answer(&r.core, "never");
    r.core.browser_submit(id, caught("erin", "pw-2")).await;
    a.await.unwrap();
    let core = r.core.clone();
    no_sheet(&r.core, async move {
        core.browser_submit(id, caught("frank", "pw-3")).await
    })
    .await;
}

#[spectra_rt::test]
async fn one_sign_in_caught_twice_is_offered_once() {
    let r = rig("", "zen", Focused::default()).await;
    let (id, _) = extension(&r.core);
    let a = answer(&r.core, "");
    r.core.browser_submit(id, caught("gina", "pw-g")).await;
    a.await.unwrap();
    let core = r.core.clone();
    no_sheet(&r.core, async move {
        core.browser_submit(id, caught("gina", "pw-g")).await
    })
    .await;
}

/// Over the socket: a browser client's session is its peer's parent
/// process, it gets no state and may not search or quit; another client
/// may not send browser messages.
#[spectra_rt::test]
async fn over_the_socket_a_browser_client_is_narrow() {
    use spectra_rt::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, NextLine};
    use spectra_rt::net::{UnixListener, UnixStream};

    let r = rig("", "zen", Focused::default()).await;
    let t = tempfile::tempdir().unwrap();
    let path = t.path().join("s-vault");
    let (quit, mut quits) = mpsc::unbounded_channel();
    let (_bye, bye) = spectra_rt::sync::watch::channel(false);
    let ctx = Arc::new(crate::service::clients::Ctx {
        core: r.core.clone(),
        bye,
        quit,
        hello: "{\"type\":\"hello\",\"version\":1,\"pid\":1}\n".into(),
        clients: Default::default(),
    });
    let server = spectra_rt::spawn(crate::service::clients::serve(
        UnixListener::bind(&path).unwrap(),
        ctx,
    ));
    let me = std::fs::read_to_string("/proc/self/stat").unwrap();
    let parent = super::peer::parent(&me).unwrap();

    let mut w = UnixStream::connect(&path).await.unwrap();
    let mut lines = BufReader::new(w.clone()).lines();
    for l in [
        r#"{"type":"hello","client":"browser"}"#,
        r#"{"type":"search","query":""}"#,
        r#"{"type":"quit"}"#,
        r#"{"type":"browser_focus","tab":1,"frame":0,"field":"f","origin":"https://x.org","kind":"password"}"#,
    ] {
        w.write_all(format!("{l}\n").as_bytes()).await.unwrap();
    }
    assert!(
        lines
            .next_line()
            .await
            .unwrap()
            .unwrap()
            .contains("\"hello\"")
    );
    spectra_rt::time::sleep(Duration::from_millis(200)).await;
    let id = r
        .core
        .browsers
        .of(parent)
        .expect("a session for the peer's parent");
    let f = FieldRef {
        tab: 1,
        frame: 0,
        field: "f".into(),
    };
    assert!(r.core.browsers.still(id, &f));
    let q = spectra_rt::time::timeout(Duration::from_millis(50), quits.recv()).await;
    assert!(q.is_err(), "a browser may not quit the service");
    let quiet = spectra_rt::time::timeout(Duration::from_millis(200), lines.next_line()).await;
    assert!(quiet.is_err(), "no state, no items: {quiet:?}");
    drop((w, lines));
    spectra_rt::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(r.core.browsers.of(parent), None, "gone with its connection");

    // The shell can't pose as a browser.
    let mut w = UnixStream::connect(&path).await.unwrap();
    for l in [
        r#"{"type":"hello","client":"shell"}"#,
        r#"{"type":"browser_focus","tab":1,"frame":0,"field":"g","origin":"https://x.org","kind":"password"}"#,
    ] {
        w.write_all(format!("{l}\n").as_bytes()).await.unwrap();
    }
    spectra_rt::time::sleep(Duration::from_millis(150)).await;
    assert_eq!(r.core.browsers.of(parent), None);
    server.abort();
}

#[test]
fn the_log_names_an_old_add_on() {
    let m: ClientMsg = serde_json::from_str(
        r#"{"type":"hello","client":"browser","addon":"browser@spectra.local"}"#,
    )
    .unwrap();
    let ClientMsg::Hello { client, addon } = m else {
        panic!()
    };
    assert_eq!(client, "browser");
    let old = super::opened(42, &addon);
    assert!(old.contains("pid 42") && old.contains("old 0.1.x"), "{old}");
    let new = super::opened(42, "browser@spectra-org.github.io");
    assert!(!new.contains("old"), "{new}");
    // A host from before the add-on was named.
    let m: ClientMsg = serde_json::from_str(r#"{"type":"hello","client":"browser"}"#).unwrap();
    assert!(matches!(m, ClientMsg::Hello { ref addon, .. } if addon.is_empty()));
    assert!(super::opened(1, "").contains("add-on unknown"));
}
