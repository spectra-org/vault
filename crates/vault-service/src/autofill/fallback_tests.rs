//! The fill key with nothing to fill (`[autofill] fallback`): nothing by
//! default, or a short hint; a login for the window or a field still opens
//! the picker.
//! (`passwords` starts the real Passwords app: not run here.)

use std::time::Duration;

use spectra_rt::sync::broadcast::Receiver;
use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::Sheet;

use super::field::{FieldKind, Focused};
use super::tests::{answer, rig};

/// The next sheet shown within 2 s.
async fn next_sheet(rx: &mut Receiver<ServerMsg>) -> Option<Sheet> {
    spectra_rt::time::timeout(Duration::from_secs(2), async {
        loop {
            if let Ok(ServerMsg::Sheet { sheet, .. }) = rx.recv().await {
                return sheet;
            }
        }
    })
    .await
    .ok()
}

fn text_field(host: &str) -> Focused {
    Focused {
        kind: FieldKind::Text,
        host: Some(host.into()),
        url: Some(format!("https://{host}/")),
    }
}

#[spectra_rt::test]
async fn no_field_and_no_login_does_nothing_by_default() {
    let r = rig("", "kitty", Focused::default()).await;
    let mut rx = r.core.sheets.subscribe();
    assert_eq!(r.core.fill().await.unwrap(), "");
    assert!(next_sheet(&mut rx).await.is_none(), "no sheet at all");
    // Locked: no unlock sheet either.
    r.core.lock(None, "test");
    let mut rx = r.core.sheets.subscribe();
    assert_eq!(r.core.fill().await.unwrap(), "");
    assert!(next_sheet(&mut rx).await.is_none());
}

#[spectra_rt::test]
async fn fallback_hint_shows_a_hint() {
    let r = rig(
        "[autofill]\nfallback = \"hint\"\n",
        "kitty",
        Focused::default(),
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    let note = r.core.fill().await.unwrap();
    assert_eq!(note, super::fill::HINT_TEXT);
    let Some(Sheet::Hint { text }) = next_sheet(&mut rx).await else {
        panic!("the hint, not WL1")
    };
    assert_eq!(text, "No login field here");
    // Locked: no unlock sheet just for that.
    r.core.lock(None, "test");
    let mut rx = r.core.sheets.subscribe();
    r.core.fill().await.unwrap();
    assert!(matches!(
        next_sheet(&mut rx).await,
        Some(Sheet::Hint { .. })
    ));
}

#[spectra_rt::test]
async fn a_login_for_the_window_or_a_field_still_opens_the_picker() {
    // The app's own login (app://), no field known.
    let r = rig("", "org.gnome.Forge", Focused::default()).await;
    let sheet = answer(&r.core, "");
    let _ = r.core.fill().await;
    assert!(matches!(sheet.await.unwrap(), Sheet::WhichLogin { .. }));
    // A text field without a login for it: every login to choose from.
    let r = rig("", "kitty", text_field("nowhere.test")).await;
    let sheet = answer(&r.core, "");
    let _ = r.core.fill().await;
    let Sheet::WhichLogin { choices, .. } = sheet.await.unwrap() else {
        panic!("WL1")
    };
    assert_eq!(choices.len(), 3);
}

#[spectra_rt::test]
async fn fallback_picker_keeps_the_old_way() {
    let r = rig(
        "[autofill]\nfallback = \"picker\"\n",
        "kitty",
        Focused::default(),
    )
    .await;
    let sheet = answer(&r.core, "");
    let _ = r.core.fill().await;
    let Sheet::WhichLogin { choices, .. } = sheet.await.unwrap() else {
        panic!("WL1")
    };
    assert_eq!(choices.len(), 3, "every login");
}
