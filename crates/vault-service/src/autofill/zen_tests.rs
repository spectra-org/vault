//! The user's Zen round (2026-11-26) on fakes: the extension connected but
//! silent for the page's field (an older content script, a page loaded
//! before it, a reconnect after a vault restart) leaves the field to
//! AT-SPI; both accounts locked with work kept out of zen-beta offers
//! personal, in the bubble and on the fill key's unlock; a page without a
//! login of its own (auth.… for a login saved for ldap.…) still offers
//! "Other logins…", the fill key opens its search; a fill's code is
//! copied (`totp = "auto"`) and a fill from the Fill sheet opens the code
//! step too.

use std::time::Duration;

use spectra_vault_core::sheet::Sheet;

use super::atspi::watch::Event;
use super::atspi::wire::{ROLE_ENTRY, ROLE_PASSWORD_TEXT};
use super::bubble_tests::focus_on;
use super::field::{FieldKind, Focused};
use super::follow_tests::{answer, shown};
use super::tests::{ITEMS, Rig, rig_with};
use crate::browser::tests::{extension, report};
use spectra_vault_core::browser::FieldKind as BrowserKind;

const WORK: &str = r#"[
 {"id":"9","name":"Work SSO","username":"bob@work","password":"pw-work","uris":["https://login.example.org"]}
]"#;
const LDAP: &str = r#"[
 {"id":"5","name":"LDAP","username":"alice","password":"pw-ldap","totp":"JBSWY3DPEHPK3PXP","uris":["https://ldap.example.net"]}
]"#;
const AUTH: Option<&str> = Some("auth.example.net");
const HOST: Option<&str> = Some("login.example.org");

fn is_code(s: &str) -> bool {
    s.len() == 6 && s.chars().all(|c| c.is_ascii_digit())
}

async fn locked_both(toml: &str, focused: Focused) -> Rig {
    let r = rig_with(
        toml,
        "zen-beta",
        focused,
        &[("work", WORK, false), ("personal", ITEMS, false)],
    )
    .await;
    r.core.set_scope("work", "zen-beta", false).unwrap();
    r
}

#[spectra_rt::test]
async fn a_silent_extension_leaves_a_page_login_field_to_atspi() {
    let r = rig_with("", "zen", Focused::default(), &[("personal", ITEMS, true)]).await;
    let _ = extension(&r.core);
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
        .await;
    let (_, sheet) = shown(&mut rx, 2000).await.expect("AT-SPI's bubble");
    let Sheet::Autofill { choices, field, .. } = sheet else {
        panic!()
    };
    assert_eq!(field, "username");
    assert_eq!(choices[0].id, "personal:1");
}

/// The user's Zen with the signed 0.1.1 add-on (2026-12-01): the page's
/// report came after AT-SPI's bubble; by the pick it is there, so the
/// fill goes into the page (DOM), not typed.
#[spectra_rt::test]
async fn a_report_after_the_bubble_fills_in_the_page() {
    let r = rig_with("", "zen", Focused::default(), &[("personal", ITEMS, true)]).await;
    let (id, fills) = extension(&r.core);
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
        .await;
    let (sheet, _) = shown(&mut rx, 2000).await.expect("AT-SPI's bubble");
    r.core.browsers.note(
        id,
        &report("f1", "https://login.example.org", BrowserKind::Username),
    );
    answer(&r.core, sheet, "personal:1|fill");
    for _ in 0..100 {
        if !fills.lock().unwrap().is_empty() || !r.keys.0.lock().unwrap().is_empty() {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    let f = fills.lock().unwrap().clone();
    assert_eq!(f.len(), 1, "filled by the extension");
    assert_eq!(
        (f[0].username.as_deref(), f[0].password.as_deref()),
        (Some("alice"), Some("pw-ex"))
    );
    assert!(r.keys.0.lock().unwrap().is_empty(), "nothing typed");
}

/// A late report of another frame's origin or kind is not the bubble's
/// field: typed as AT-SPI's.
#[spectra_rt::test]
async fn a_late_report_of_another_origin_is_not_taken() {
    let r = rig_with("", "zen", Focused::default(), &[("personal", ITEMS, true)]).await;
    let (id, fills) = extension(&r.core);
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
        .await;
    let (sheet, _) = shown(&mut rx, 2000).await.expect("AT-SPI's bubble");
    r.core.browsers.note(
        id,
        &report("f1", "https://ads.evil.test", BrowserKind::Username),
    );
    answer(&r.core, sheet, "personal:1|fill");
    for _ in 0..100 {
        if !r.keys.0.lock().unwrap().is_empty() {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(fills.lock().unwrap().is_empty(), "not into another frame");
    assert!(!r.keys.0.lock().unwrap().is_empty(), "typed");
}

#[spectra_rt::test]
async fn both_locked_and_work_kept_out_the_bubble_unlocks_personal() {
    let r = locked_both("", Focused::default()).await;
    let _ = extension(&r.core);
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
        .await;
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the unlock");
    let Sheet::Autofill { locked, unlock, .. } = sheet else {
        panic!()
    };
    assert_eq!(locked, "personal", "the only account allowed here");
    assert!(unlock.is_empty());
}

#[spectra_rt::test]
async fn the_fill_sheet_unlocks_an_account_allowed_here() {
    let page = Focused {
        kind: FieldKind::Text,
        host: HOST.map(Into::into),
        url: Some("https://login.example.org/".into()),
    };
    let r = locked_both("", page).await;
    // A sheets client that cancels the first sheet and keeps it.
    let sheet = super::tests::answer(&r.core, "");
    let _ = r.core.fill().await;
    let Sheet::Unlock { account, .. } = sheet.await.unwrap() else {
        panic!("not the unlock")
    };
    assert_eq!(account, "personal", "work is kept out of zen-beta");
}

#[spectra_rt::test]
async fn a_page_without_its_own_login_offers_other_logins() {
    let r = rig_with("", "zen", Focused::default(), &[("personal", LDAP, true)]).await;
    // The page says it is a user name field (AT-SPI's "password near"
    // alone is not enough for the search, see the next test).
    let (id, _) = extension(&r.core);
    r.core.browsers.note(
        id,
        &report("f1", "https://auth.example.net", BrowserKind::Username),
    );
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, AUTH))
        .await;
    let (id, sheet) = shown(&mut rx, 2000).await.expect("Other logins… alone");
    let Sheet::Autofill { choices, more, .. } = sheet else {
        panic!()
    };
    assert!(choices.is_empty());
    assert_eq!(more, 1, "every login waits under Other logins…");
    // The search, the pick, the question, the fill.
    answer(&r.core, id, "other");
    let (_, sheet) = shown(&mut rx, 2000).await.expect("expanded");
    assert!(matches!(&sheet, Sheet::Autofill { expanded: true, all, .. } if all.len() == 1));
    answer(&r.core, id, "personal:5|fill");
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the question");
    assert!(matches!(
        sheet,
        Sheet::Autofill {
            confirm: Some(_),
            ..
        }
    ));
}

#[spectra_rt::test]
async fn a_user_name_field_by_atspi_alone_gets_no_search() {
    // A search box near a hidden sign-in dialog looks the same to AT-SPI.
    let r = rig_with("", "zen", Focused::default(), &[("personal", LDAP, true)]).await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, AUTH))
        .await;
    assert!(shown(&mut rx, 500).await.is_none());
    // Its password field is sure.
    r.core
        .autofill_event(focus_on(2, ROLE_PASSWORD_TEXT, true, AUTH))
        .await;
    let (_, sheet) = shown(&mut rx, 2000).await.expect("Other logins…");
    assert!(matches!(sheet, Sheet::Autofill { more: 1, .. }));
}

#[spectra_rt::test]
async fn others_off_keeps_the_old_silence() {
    let r = rig_with(
        "[autofill]\nothers = false\n",
        "zen",
        Focused::default(),
        &[("personal", LDAP, true)],
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, AUTH))
        .await;
    assert!(shown(&mut rx, 500).await.is_none());
}

#[spectra_rt::test]
async fn the_fill_key_without_a_match_opens_the_search() {
    let r = rig_with(
        "[autofill]\nshow = \"key\"\n",
        "zen",
        Focused::default(),
        &[("personal", LDAP, true)],
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, AUTH))
        .await;
    assert!(r.core.autofill_key().await);
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the search");
    let Sheet::Autofill {
        expanded,
        keyboard,
        all,
        ..
    } = sheet
    else {
        panic!()
    };
    assert!(expanded && keyboard);
    assert_eq!(all.len(), 1);
    assert!(r.keys.0.lock().unwrap().is_empty());
}

/// The keys typed once `n` parts are there (or after 3 s).
async fn typed(r: &Rig, n: usize) -> Vec<String> {
    for _ in 0..150 {
        if r.keys.0.lock().unwrap().len() >= n {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    r.keys.0.lock().unwrap().clone()
}

#[spectra_rt::test]
async fn auto_copies_the_code_right_after_the_fill() {
    let r = rig_with(
        "[autofill]\nshow = \"key\"\n",
        "zen",
        Focused::default(),
        &[("personal", LDAP, true)],
    )
    .await;
    r.core
        .autofill_event(focus_on(
            1,
            ROLE_PASSWORD_TEXT,
            true,
            Some("ldap.example.net"),
        ))
        .await;
    assert!(r.core.autofill_key().await);
    assert_eq!(typed(&r, 1).await, ["pw-ldap"]);
    for _ in 0..100 {
        if r.clip.text.lock().unwrap().is_some() {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    let copied = r.clip.text.lock().unwrap().clone().unwrap_or_default();
    assert!(is_code(&copied), "copied: {copied:?}");
    // And the code field still gets it typed.
    super::follow_tests::code_step(&r.core).await;
    let mut ev = focus_on(2, ROLE_ENTRY, false, Some("ldap.example.net"));
    if let Event::Focus(f) = &mut ev {
        f.code_like = true;
    }
    r.core.autofill_event(ev).await;
    let keys = typed(&r, 2).await;
    assert!(keys.len() == 2 && is_code(&keys[1]), "{keys:?}");
}

#[spectra_rt::test]
async fn a_fill_from_the_fill_sheet_opens_the_code_step() {
    let page = Focused {
        kind: FieldKind::Password,
        host: Some("ldap.example.net".into()),
        url: Some("https://ldap.example.net/".into()),
    };
    let r = rig_with(
        "[type]\nenable = true\ndelay_ms = 100\n[autofill]\nenable = true\ntotp = \"bubble\"\n",
        "zen",
        page,
        &[("personal", LDAP, true)],
    )
    .await;
    let _sheet = super::tests::answer(&r.core, "personal:5|type");
    r.core.fill().await.unwrap();
    assert_eq!(typed(&r, 1).await, ["pw-ldap"]);
    super::follow_tests::code_step(&r.core).await;
}
