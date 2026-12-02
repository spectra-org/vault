//! The bubble in a browser that tells no page and has no extension:
//! qutebrowser (QtWebEngine through Qt's AT-SPI bridge: login fields with
//! roles, states and extents, but no Document interface, so no address;
//! seen on a GitHub-shaped form, tools/vault-test/atspi.sh qutebrowser),
//! and a browser-like class without a connected extension.

use std::time::Duration;

use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::Sheet;

use super::atspi::watch::Event;
use super::atspi::wire::{ROLE_ENTRY, ROLE_PASSWORD_TEXT};
use super::bubble_tests::{focus, focus_on};
use super::field::Focused;
use super::tests::{answer, rig};

const QUTE: &str = "org.qutebrowser.qutebrowser";

/// The first sheet within a second (None: none went out).
async fn first_sheet(
    rx: &mut spectra_rt::sync::broadcast::Receiver<ServerMsg>,
) -> Option<(u64, Sheet)> {
    spectra_rt::time::timeout(Duration::from_secs(1), async {
        loop {
            if let Ok(ServerMsg::Sheet { id, sheet }) = rx.recv().await {
                return (id, sheet);
            }
        }
    })
    .await
    .ok()
}

#[spectra_rt::test]
async fn a_login_field_without_a_page_still_gets_the_bubble() {
    let r = rig("", QUTE, Focused::default()).await;
    let mut rx = r.core.sheets.subscribe();
    r.core.autofill_event(focus(ROLE_ENTRY, true, None)).await;
    let Some((id, sheet)) = first_sheet(&mut rx).await else {
        panic!("no bubble at a login field of a browser that tells no page");
    };
    let Sheet::Autofill {
        field,
        choices,
        more,
        host,
        ..
    } = sheet
    else {
        panic!("not the bubble: {sheet:?}");
    };
    assert_eq!(field, "username");
    assert_eq!(host, "");
    assert!(choices.is_empty(), "no login is the window's own");
    assert_eq!(more, 3, "every login waits under Other logins…");

    // "Other logins…": the search over every login, in place.
    r.core.sheet_answer(
        id,
        spectra_vault_core::sheet::Answer {
            ok: true,
            choice: "other".into(),
            ..Default::default()
        },
    );
    let Some((_, Sheet::Autofill { expanded, all, .. })) = first_sheet(&mut rx).await else {
        panic!("no expanded bubble");
    };
    assert!(expanded);
    assert_eq!(all.len(), 3);
}

/// The qutebrowser bridge reports the focused window's origin: its logins.
#[spectra_rt::test]
async fn the_bridge_origin_gives_the_page_its_logins() {
    let r = rig("", QUTE, Focused::default()).await;
    r.core.fill_ports.lock().unwrap().page =
        std::sync::Arc::new(super::page::FixedPage("https://login.example.org".into()));
    let mut rx = r.core.sheets.subscribe();
    r.core.autofill_event(focus(ROLE_ENTRY, true, None)).await;
    let Some((_, Sheet::Autofill { host, choices, .. })) = first_sheet(&mut rx).await else {
        panic!("no bubble");
    };
    assert_eq!(host, "login.example.org");
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].id, "personal:1");
    // The accessibility tree's own page wins over a report.
    let r = rig("", QUTE, Focused::default()).await;
    r.core.fill_ports.lock().unwrap().page =
        std::sync::Arc::new(super::page::FixedPage("https://other.net".into()));
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_ENTRY, true, Some("login.example.org")))
        .await;
    let Some((_, Sheet::Autofill { host, .. })) = first_sheet(&mut rx).await else {
        panic!("no bubble");
    };
    assert_eq!(host, "login.example.org");
}

/// `others = false`: not even the search alone.
#[spectra_rt::test]
async fn a_page_without_a_login_still_gets_none() {
    let r = rig("[autofill]\nothers = false\n", QUTE, Focused::default()).await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, Some("nowhere.test")))
        .await;
    assert!(first_sheet(&mut rx).await.is_none());
}

/// The page-less bubble is qutebrowser's alone: Zen (an `about:` page, a
/// frame without an address, no extension) or any other app with a field
/// and no page, and nothing for its class: no bubble, as before.
#[spectra_rt::test]
async fn elsewhere_a_field_without_a_page_gets_nothing() {
    for class in ["zen", "firefox", "chromium", "org.example.Tool"] {
        let r = rig("", class, Focused::default()).await;
        let mut rx = r.core.sheets.subscribe();
        // A text field, no login near (a search or comment box).
        r.core.autofill_event(focus(ROLE_ENTRY, false, None)).await;
        // A user name field with a password near, and a password field.
        r.core.autofill_event(focus(ROLE_ENTRY, true, None)).await;
        r.core
            .autofill_event(focus(ROLE_PASSWORD_TEXT, true, None))
            .await;
        // A profile page: no password
        // field anywhere, its search box with and without the page's address.
        r.core
            .autofill_event(focus(ROLE_ENTRY, false, Some("www.artstation.com")))
            .await;
        r.core.autofill_event(focus(ROLE_ENTRY, false, None)).await;
        // …or a hidden sign-in dialog's password field counted as near.
        r.core
            .autofill_event(focus(ROLE_ENTRY, true, Some("www.artstation.com")))
            .await;
        assert!(first_sheet(&mut rx).await.is_none(), "{class}: a bubble");
    }
    // In qutebrowser too, a field with no login near is no login field.
    let r = rig("", QUTE, Focused::default()).await;
    let mut rx = r.core.sheets.subscribe();
    r.core.autofill_event(focus(ROLE_ENTRY, false, None)).await;
    assert!(
        first_sheet(&mut rx).await.is_none(),
        "qutebrowser search box"
    );
}

/// A browser-like class with no extension connected (another browser's
/// is): AT-SPI's word stands, at once.
#[spectra_rt::test]
async fn a_browser_without_its_extension_takes_the_atspi_path() {
    for class in ["chromium", "zen", QUTE] {
        let r = rig("", class, Focused::default()).await;
        let (tx, _keep) = spectra_rt::sync::mpsc::unbounded_channel();
        r.core.browsers.open(4242, tx);
        let a = answer(&r.core, "");
        let t = std::time::Instant::now();
        r.core
            .autofill_event(focus(ROLE_PASSWORD_TEXT, true, Some("login.example.org")))
            .await;
        assert!(
            t.elapsed() < Duration::from_millis(200),
            "{class}: waited for an extension"
        );
        let Sheet::Autofill { choices, .. } = a.await.unwrap() else {
            panic!("{class}: not the bubble")
        };
        assert_eq!(choices[0].id, "personal:1", "{class}");
    }
}

/// A probe whose answer to "does the field still have the focus?" is fixed.
struct Holds(bool);

impl super::field::FieldProbe for Holds {
    fn focused(&self, _pid: u32) -> super::field::ProbeFuture<'_> {
        Box::pin(async { Focused::default() })
    }
    fn holds_focus(&self, _object: &(String, String)) -> super::field::AliveFuture<'_> {
        let h = self.0;
        Box::pin(async move { Some(h) })
    }
}

/// "Other logins…", a pick in its search: the bubble's search field took
/// the focus (another app's focus event) and the field its blur; the
/// field still has the focus in its app, so the pick is typed. When the
/// app says it lost it, nothing is.
#[spectra_rt::test]
async fn a_pick_in_the_search_fills_the_field_it_was_for() {
    for holds in [true, false] {
        let r = rig("", QUTE, Focused::default()).await;
        r.core.fill_ports.lock().unwrap().field = std::sync::Arc::new(Holds(holds));
        let mut rx = r.core.sheets.subscribe();
        r.core.autofill_event(focus(ROLE_ENTRY, true, None)).await;
        let (id, _) = first_sheet(&mut rx).await.expect("the bubble");
        let say = |id, choice: &str| {
            r.core.sheet_answer(
                id,
                spectra_vault_core::sheet::Answer {
                    ok: true,
                    choice: choice.into(),
                    ..Default::default()
                },
            )
        };
        say(id, "other");
        let (id, _) = first_sheet(&mut rx).await.expect("Other logins…");
        // The bubble's search field (the sheets app) gets the focus.
        let mut search = focus_on(3, ROLE_ENTRY, false, None);
        if let Event::Focus(f) = &mut search {
            f.pid = 4;
            f.object.0 = ":1.9".into();
        }
        r.core.autofill_event(search).await;
        r.core
            .autofill_event(Event::Blur((
                ":1.5".into(),
                "/org/a11y/atspi/accessible/9".into(),
            )))
            .await;
        say(id, "personal:1|fill");
        let wait = if holds { 500 } else { 2000 };
        spectra_rt::time::sleep(Duration::from_millis(wait)).await;
        let keys = r.keys.0.lock().unwrap().clone();
        if holds {
            assert_eq!(keys, ["alice", "<Tab>", "pw-ex"]);
        } else {
            assert!(keys.is_empty(), "typed into another field: {keys:?}");
        }
    }
}
