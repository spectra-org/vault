//! A login field that has the focus before it can be offered, on `Core`
//! with fakes: an autofocused field whose page is still laid out (no size
//! in its focus event) gets the bubble once it has one, without a refocus,
//! once; not when the focus left it meanwhile; in a browser with the
//! extension, a report that comes after AT-SPI's focus (the content script
//! starts when the page is idle) brings it too; with the vault locked the
//! unlock row, then the logins after an unlock elsewhere.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use spectra_vault_core::browser::FieldKind as BrowserKind;
use spectra_vault_core::protocol::{Method, ServerMsg};
use spectra_vault_core::sheet::Sheet;

use super::atspi::watch::Event;
use super::atspi::wire::{ROLE_ENTRY, ROLE_PASSWORD_TEXT};
use super::bubble_tests::focus;
use super::field::{AliveFuture, ExtentsFuture, FieldProbe, Focused, ProbeFuture};
use super::follow_tests::shown;
use super::tests::{ITEMS, Rig, rig, rig_with};
use crate::browser::tests::{extension, report};
use crate::secret::Secret;

const HOST: Option<&str> = Some("login.example.org");
const SIZE: (i32, i32, i32, i32) = (100, 200, 300, 36);

/// The field's extents as the app tells them now (None: no size yet).
#[derive(Default)]
struct LateSize(Mutex<Option<(i32, i32, i32, i32)>>);

impl FieldProbe for LateSize {
    fn focused(&self, _pid: u32) -> ProbeFuture<'_> {
        Box::pin(async { Focused::default() })
    }
    fn alive(&self, _object: &(String, String)) -> AliveFuture<'_> {
        Box::pin(async { Some(true) })
    }
    fn extents(&self, _object: &(String, String)) -> ExtentsFuture<'_> {
        let e = *self.0.lock().unwrap();
        Box::pin(async move { e })
    }
}

fn late(r: &Rig) -> Arc<LateSize> {
    let p = Arc::new(LateSize::default());
    r.core.fill_ports.lock().unwrap().field = p.clone();
    p
}

/// `ev` as the watcher sends it for a field not laid out yet.
fn sizeless(ev: Event) -> Event {
    match ev {
        Event::Focus(mut f) => {
            f.extents = (0, 0, 0, 0);
            Event::Focus(f)
        }
        e => e,
    }
}

/// How many bubbles go out within `ms`.
async fn count(rx: &mut spectra_rt::sync::broadcast::Receiver<ServerMsg>, ms: u64) -> usize {
    let mut n = 0;
    let _ = spectra_rt::time::timeout(Duration::from_millis(ms), async {
        loop {
            if let Ok(ServerMsg::Sheet { .. }) = rx.recv().await {
                n += 1;
            }
        }
    })
    .await;
    n
}

#[spectra_rt::test]
async fn an_autofocused_field_gets_the_bubble_once_it_has_a_size() {
    let r = rig("", "zen", Focused::default()).await;
    let probe = late(&r);
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(sizeless(focus(ROLE_PASSWORD_TEXT, true, HOST)))
        .await;
    assert!(shown(&mut rx, 300).await.is_none(), "no place yet");
    *probe.0.lock().unwrap() = Some(SIZE);
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the bubble, no refocus");
    let Sheet::Autofill {
        x,
        y,
        w,
        h,
        choices,
        ..
    } = sheet
    else {
        panic!("not the bubble")
    };
    assert_eq!((x, y, w, h), SIZE);
    assert_eq!(choices[0].id, "personal:1");
    assert_eq!(count(&mut rx, 800).await, 0, "once");
}

#[spectra_rt::test]
async fn not_when_the_focus_left_the_field_meanwhile() {
    let r = rig("", "zen", Focused::default()).await;
    let probe = late(&r);
    let mut rx = r.core.sheets.subscribe();
    let ev = sizeless(focus(ROLE_PASSWORD_TEXT, true, HOST));
    let Event::Focus(f) = &ev else { panic!() };
    let object = f.object.clone();
    r.core.autofill_event(ev).await;
    r.core.autofill_event(Event::Blur(object)).await;
    *probe.0.lock().unwrap() = Some(SIZE);
    assert_eq!(count(&mut rx, 1000).await, 0);
}

#[spectra_rt::test]
async fn the_extensions_late_report_brings_the_bubble() {
    // No page from AT-SPI yet, the content script reports a while later.
    let r = rig("", "zen", Focused::default()).await;
    let (id, _) = extension(&r.core);
    let mut rx = r.core.sheets.subscribe();
    r.core.autofill_event(focus(ROLE_ENTRY, false, None)).await;
    assert!(shown(&mut rx, 300).await.is_none());
    r.core.browsers.note(
        id,
        &report("f1", "https://login.example.org", BrowserKind::Username),
    );
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the bubble");
    let Sheet::Autofill { host, field, .. } = sheet else {
        panic!("not the bubble")
    };
    assert_eq!(
        (host.as_str(), field.as_str()),
        ("login.example.org", "username")
    );
    assert_eq!(count(&mut rx, 800).await, 0, "once");
}

#[spectra_rt::test]
async fn locked_the_unlock_then_the_logins_for_the_field_still_focused() {
    let r = rig_with("", "zen", Focused::default(), &[("personal", ITEMS, false)]).await;
    let probe = late(&r);
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(sizeless(focus(ROLE_PASSWORD_TEXT, true, HOST)))
        .await;
    *probe.0.lock().unwrap() = Some(SIZE);
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the unlock");
    assert!(matches!(&sheet, Sheet::Autofill { locked, .. } if locked == "personal"));
    // Unlocked in the app (the service's task rechecks on the change).
    r.core
        .unlock("personal", Secret::text("pw-a".into()), Method::Password)
        .await
        .unwrap();
    r.core.autofill_recheck().await;
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the logins");
    let Sheet::Autofill { choices, .. } = sheet else {
        panic!()
    };
    assert_eq!(choices[0].id, "personal:1");
}
