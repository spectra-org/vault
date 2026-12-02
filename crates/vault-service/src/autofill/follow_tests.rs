//! The bubble after an answer and with its window, on `Core` with fakes:
//! a fill's own Tab focus opens nothing, nor does the same field again;
//! another field does; Esc keeps it closed the same way; the fill key
//! always opens it. Fake compositor changes (another window focused, the
//! window back, moved, resized) hide, bring back, move and hide it.

use std::sync::Arc;
use std::time::Duration;

use spectra_rt::sync::broadcast::Receiver;
use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::{Answer, Sheet};

use super::Ports;
use super::atspi::watch::Event;
use super::atspi::wire::{ROLE_ENTRY, ROLE_PASSWORD_TEXT};
use super::bubble_tests::focus_on;
use super::field::{FixedField, Focused};
use super::tests::{Rig, rig};
use super::window::{FixedWindow, Window};
use crate::service::Core;

const HOST: Option<&str> = Some("login.example.org");

/// The next bubble shown within `ms` (its id and sheet), skipping the rest.
pub(super) async fn shown(rx: &mut Receiver<ServerMsg>, ms: u64) -> Option<(u64, Sheet)> {
    spectra_rt::time::timeout(Duration::from_millis(ms), async {
        loop {
            if let Ok(ServerMsg::Sheet { id, sheet }) = rx.recv().await {
                return (id, sheet);
            }
        }
    })
    .await
    .ok()
}

/// Whether bubble `id` went within `ms`.
pub(super) async fn gone(rx: &mut Receiver<ServerMsg>, id: u64, ms: u64) -> bool {
    spectra_rt::time::timeout(Duration::from_millis(ms), async {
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

/// Once a fill's code step is recorded (it comes after the typed keys).
pub(super) async fn code_step(core: &Arc<Core>) {
    for _ in 0..300 {
        if core.autofill.lock().unwrap().filled.is_some() {
            return;
        }
        spectra_rt::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no code step recorded");
}

pub(super) fn answer(core: &Arc<Core>, id: u64, choice: &str) {
    core.sheet_answer(
        id,
        Answer {
            ok: !choice.is_empty(),
            choice: choice.into(),
            ..Default::default()
        },
    );
}

async fn typed(r: &Rig, n: usize) {
    for _ in 0..200 {
        if r.keys.0.lock().unwrap().len() >= n {
            return;
        }
        spectra_rt::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("not typed: {:?}", r.keys.0.lock().unwrap());
}

fn set_window(core: &Core, address: &str, at: (i32, i32), size: (i32, i32)) {
    *core.fill_ports.lock().unwrap() = Ports {
        window: Arc::new(FixedWindow(Some(Window {
            address: address.into(),
            class: "zen".into(),
            pid: 77,
            at,
            size,
        }))),
        field: Arc::new(FixedField(Focused::default())),
        mods: Arc::new(crate::output::mods::Unknown),
        page: Arc::new(super::page::NoPages),
    };
}

#[spectra_rt::test]
async fn after_a_fill_only_another_field_opens_it_again() {
    let r = rig(
        "[autofill]\nhint_key = \"SUPER SHIFT P\"\n",
        "zen",
        Focused::default(),
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
        .await;
    let (id, sheet) = shown(&mut rx, 2000).await.expect("the bubble");
    let Sheet::Autofill { hint, more, .. } = sheet else {
        panic!()
    };
    assert_eq!((hint.as_str(), more), ("SUPER SHIFT P", 0));
    answer(&r.core, id, "personal:1|fill");
    typed(&r, 3).await;
    // The typed Tab moved the focus to the password field: our own move.
    r.core
        .autofill_event(focus_on(2, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    assert!(shown(&mut rx, 300).await.is_none(), "not on our own Tab");
    spectra_rt::time::sleep(Duration::from_millis(1100)).await;
    // The same field again (the app re-sent its focus): still closed.
    r.core
        .autofill_event(focus_on(2, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    assert!(shown(&mut rx, 300).await.is_none(), "same field: closed");
    // The user clicks into the user name field: open again.
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
        .await;
    assert!(
        shown(&mut rx, 2000).await.is_some(),
        "another field opens it"
    );
}

#[spectra_rt::test]
async fn esc_keeps_it_closed_until_the_field_is_left_and_the_key_always_opens() {
    let r = rig("", "zen", Focused::default()).await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(2, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the bubble");
    answer(&r.core, id, "");
    assert!(gone(&mut rx, id, 1000).await);
    r.core
        .autofill_event(focus_on(2, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    assert!(shown(&mut rx, 300).await.is_none(), "dismissed: closed");
    // The fill key fills anyway (one clear match: no bubble).
    assert!(r.core.autofill_key().await);
    for _ in 0..100 {
        if !r.keys.0.lock().unwrap().is_empty() {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(*r.keys.0.lock().unwrap(), ["pw-ex"]);
    assert!(shown(&mut rx, 300).await.is_none());
    // The typing's own focus moves are over.
    spectra_rt::time::sleep(super::bubble::QUIET).await;
    // Leaving the field (its blur) and coming back opens it.
    r.core
        .autofill_event(Event::Blur((
            ":1.5".into(),
            "/org/a11y/atspi/accessible/2".into(),
        )))
        .await;
    r.core
        .autofill_event(focus_on(2, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    assert!(shown(&mut rx, 2000).await.is_some(), "back in the field");
}

#[spectra_rt::test]
async fn it_hides_with_its_window_comes_back_moves_and_goes_on_a_resize() {
    let r = rig("", "zen", Focused::default()).await;
    set_window(&r.core, "0xabc", (0, 0), (1200, 900));
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(2, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the bubble");
    // A workspace switch: another window has the focus.
    set_window(&r.core, "0xdef", (0, 0), (800, 600));
    r.core.autofill_window().await;
    assert!(gone(&mut rx, id, 1000).await, "hidden with its window");
    r.core.autofill_window().await;
    assert!(shown(&mut rx, 300).await.is_none());
    // Back: the field still has the focus, so the bubble returns.
    set_window(&r.core, "0xabc", (0, 0), (1200, 900));
    r.core.autofill_window().await;
    let (id, sheet) = shown(&mut rx, 2000).await.expect("back with the window");
    assert!(matches!(sheet, Sheet::Autofill { x: 100, y: 200, .. }));
    // Moved to the next monitor: the bubble moves along.
    set_window(&r.core, "0xabc", (1920, 40), (1200, 900));
    r.core.autofill_window().await;
    let (id2, sheet) = shown(&mut rx, 2000).await.expect("moved");
    assert!(matches!(
        sheet,
        Sheet::Autofill {
            x: 2020,
            y: 240,
            ..
        }
    ));
    assert_ne!(id, id2);
    // Resized: the field's place is unknown now.
    set_window(&r.core, "0xabc", (1920, 40), (900, 900));
    r.core.autofill_window().await;
    assert!(gone(&mut rx, id2, 1000).await);
    // Not away (resized): no comeback on the next event.
    set_window(&r.core, "0xabc", (1920, 40), (900, 900));
    r.core.autofill_window().await;
    assert!(shown(&mut rx, 300).await.is_none());
}

#[spectra_rt::test]
async fn a_blur_while_away_means_no_comeback() {
    let r = rig("", "zen", Focused::default()).await;
    set_window(&r.core, "0xabc", (0, 0), (1200, 900));
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(2, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the bubble");
    set_window(&r.core, "0xdef", (0, 0), (800, 600));
    r.core.autofill_window().await;
    assert!(gone(&mut rx, id, 1000).await);
    r.core
        .autofill_event(Event::Blur((
            ":1.5".into(),
            "/org/a11y/atspi/accessible/2".into(),
        )))
        .await;
    set_window(&r.core, "0xabc", (0, 0), (1200, 900));
    r.core.autofill_window().await;
    assert!(
        shown(&mut rx, 300).await.is_none(),
        "the field lost its focus"
    );
}

/// The hint (121): the key bound in Hyprland unless `hint_key` says
/// otherwise; "" hides it.
#[spectra_rt::test]
async fn the_hint_is_the_bound_key_unless_the_config_overrides() {
    for (cfg, want) in [
        ("", "SUPER SHIFT P"),
        ("[autofill]\nhint_key = \"CTRL P\"\n", "CTRL P"),
        ("[autofill]\nhint_key = \"\"\n", ""),
    ] {
        let r = rig(cfg, "zen", Focused::default()).await;
        r.core.autofill.lock().unwrap().bound_key = Some("SUPER SHIFT P".into());
        let mut rx = r.core.sheets.subscribe();
        r.core
            .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
            .await;
        let (_, sheet) = shown(&mut rx, 2000).await.expect("the bubble");
        let Sheet::Autofill { hint, .. } = sheet else {
            panic!()
        };
        assert_eq!(hint, want, "{cfg:?}");
    }
}
