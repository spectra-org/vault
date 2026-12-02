//! The fill key like Bitwarden's Ctrl+Shift+L: one
//! clear match fills at once (no bubble, no flicker); a tie opens the
//! bubble with the keyboard; `submit` presses Enter; after a login with a
//! TOTP the next code field of that page gets the code by itself
//! (`totp = "auto"`), and the key on a code field types it; `clipboard`
//! copies it. Fake focus sequences as the watcher sends them.

use std::sync::Arc;
use std::time::{Duration, Instant};

use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::Sheet;

use super::atspi::watch::Event;
use super::atspi::wire::{ROLE_ENTRY, ROLE_PASSWORD_TEXT};
use super::bubble_tests::focus_on;
use super::field::Focused;
use super::follow_tests::shown;
use super::tests::{Keys, Rig, rig_with};
use crate::output::mods::ModifierProbe;

const HOST: Option<&str> = Some("login.example.org");
const ONE: &str = r#"[
 {"id":"1","name":"Example","username":"alice","password":"pw-ex","totp":"JBSWY3DPEHPK3PXP","uris":["https://login.example.org"]},
 {"id":"3","name":"Other","username":"carol","password":"pw-other","uris":["https://other.net"]}
]"#;
const TWO: &str = r#"[
 {"id":"1","name":"Example","username":"alice","password":"pw-ex","uris":["https://login.example.org"]},
 {"id":"2","name":"Example admin","username":"admin","password":"pw-admin","uris":["https://login.example.org"]}
]"#;

async fn rig(toml: &str, items: &str) -> Rig {
    rig_with(
        toml,
        "zen",
        Focused::default(),
        &[("personal", items, true)],
    )
    .await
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

/// A focused one-line field without a password nearby: a code field by its
/// name (`code_like`) or not.
fn code_field(n: u32, code_like: bool) -> Event {
    let mut ev = focus_on(n, ROLE_ENTRY, false, HOST);
    if let Event::Focus(f) = &mut ev {
        f.code_like = code_like;
    }
    ev
}

fn is_code(s: &str) -> bool {
    s.len() == 6 && s.chars().all(|c| c.is_ascii_digit())
}

#[spectra_rt::test]
async fn one_clear_match_fills_at_once_then_the_code_comes_by_itself() {
    let r = rig("[autofill]\nshow = \"key\"\n", ONE).await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
        .await;
    assert!(r.core.autofill_key().await);
    assert_eq!(typed(&r, 3).await, ["alice", "<Tab>", "pw-ex"]);
    assert!(
        !matches!(rx.try_recv(), Ok(ServerMsg::Sheet { .. })),
        "no bubble on the direct path"
    );
    // The typed Tab's focus: nothing.
    r.core
        .autofill_event(focus_on(2, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    // The TOTP page: a code field of the same site gets the code.
    r.core.autofill_event(code_field(3, true)).await;
    let keys = typed(&r, 4).await;
    assert_eq!(keys.len(), 4, "{keys:?}");
    assert!(is_code(&keys[3]), "the code: {}", keys[3]);
    assert!(
        !matches!(rx.try_recv(), Ok(ServerMsg::Sheet { .. })),
        "no bubble for the code either"
    );
}

#[spectra_rt::test]
async fn a_tie_opens_the_bubble_with_the_keyboard() {
    let r = rig("[autofill]\nshow = \"key\"\n", TWO).await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
        .await;
    assert!(r.core.autofill_key().await);
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the bubble");
    let Sheet::Autofill {
        keyboard, choices, ..
    } = sheet
    else {
        panic!()
    };
    assert!(keyboard, "Enter fills the first row");
    assert_eq!(choices.len(), 2);
    assert!(r.keys.0.lock().unwrap().is_empty());
}

#[spectra_rt::test]
async fn submit_presses_enter() {
    let r = rig("[autofill]\nshow = \"key\"\nsubmit = true\n", ONE).await;
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    assert!(r.core.autofill_key().await);
    assert_eq!(typed(&r, 2).await, ["pw-ex", "<Return>"]);
}

#[spectra_rt::test]
async fn the_key_on_a_code_field_types_the_code() {
    // `bubble`: the code is offered, not typed by itself.
    let r = rig("[autofill]\ntotp = \"bubble\"\n", ONE).await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the bubble");
    super::follow_tests::answer(&r.core, id, "personal:1|fill");
    assert_eq!(typed(&r, 1).await, ["pw-ex"]);
    super::follow_tests::code_step(&r.core).await;
    // A field without a code-like name: offered in the bubble.
    r.core.autofill_event(code_field(4, false)).await;
    let (_, sheet) = shown(&mut rx, 2000).await.expect("the code step");
    assert!(matches!(sheet, Sheet::Autofill { code: Some(_), .. }));
    // The key there types the code.
    assert!(r.core.autofill_key().await);
    let keys = typed(&r, 2).await;
    assert!(is_code(&keys[1]), "{keys:?}");
}

#[spectra_rt::test]
async fn clipboard_copies_the_code_after_the_login() {
    let r = rig("[autofill]\nshow = \"key\"\ntotp = \"clipboard\"\n", ONE).await;
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    assert!(r.core.autofill_key().await);
    assert_eq!(typed(&r, 1).await, ["pw-ex"]);
    for _ in 0..100 {
        if r.clip.text.lock().unwrap().is_some() {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    let copied = r.clip.text.lock().unwrap().clone().unwrap_or_default();
    assert!(is_code(&copied), "copied: {copied:?}");
    // No code step: a code field later gets nothing.
    r.core.autofill_event(code_field(3, true)).await;
    spectra_rt::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(r.keys.0.lock().unwrap().len(), 1);
}

/// Held until `until` (None: for ever); notes in the typed keys when it
/// first finds them up, so the order shows that nothing came before.
struct HeldMods {
    until: Option<Instant>,
    keys: Arc<Keys>,
}
impl ModifierProbe for HeldMods {
    fn held(&self) -> Option<bool> {
        let held = self.until.is_none_or(|t| Instant::now() < t);
        let mut k = self.keys.0.lock().unwrap();
        if !held && !k.iter().any(|s| s == "<mods up>") {
            k.push("<mods up>".into());
        }
        Some(held)
    }
}

fn hold(r: &Rig, until: Option<Instant>) {
    r.core.fill_ports.lock().unwrap().mods = Arc::new(HeldMods {
        until,
        keys: r.keys.clone(),
    });
}

/// SUPER+SHIFT of the fill key still down: typing waits for them
/// (else the typed keys become SUPER+SHIFT+<key> binds).
#[spectra_rt::test]
async fn the_fill_waits_until_the_modifiers_are_up() {
    let r = rig("[autofill]\nshow = \"key\"\n[type]\ndelay_ms = 100\n", ONE).await;
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
        .await;
    let start = Instant::now();
    hold(&r, Some(start + Duration::from_millis(300)));
    assert!(r.core.autofill_key().await);
    assert_eq!(typed(&r, 4).await, ["<mods up>", "alice", "<Tab>", "pw-ex"]);
    assert!(start.elapsed() >= Duration::from_millis(300));
}

/// Still held after the wait: nothing typed, the bubble instead.
#[spectra_rt::test]
async fn modifiers_held_for_ever_open_the_bubble() {
    let r = rig("[autofill]\nshow = \"key\"\n[type]\ndelay_ms = 100\n", ONE).await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_ENTRY, true, HOST))
        .await;
    hold(&r, None);
    assert!(r.core.autofill_key().await);
    let (_, sheet) = shown(&mut rx, 3000).await.expect("the bubble");
    assert!(matches!(sheet, Sheet::Autofill { keyboard: true, .. }));
    assert!(r.keys.0.lock().unwrap().is_empty());
}
