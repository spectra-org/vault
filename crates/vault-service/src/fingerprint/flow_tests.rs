//! The finger on `Core` with fakes: a key is held only after an
//! interactive unlock; VK1 opens from it on a match; three no-matches drop
//! it; `lock` with `forget` drops it; a sheet's "fingerprint" answer never
//! unlocks by itself; the key is never in a message.

use std::sync::Arc;
use std::time::Duration;

use spectra_rt::sync::broadcast;
use spectra_vault_core::config::parse_vault_toml;
use spectra_vault_core::protocol::{ClientMsg, Method, ServerMsg, line};
use spectra_vault_core::sheet::{Answer, FingerState, Sheet};

use super::Why;
use super::driven::Driven;
use super::reader::Event;
use crate::accounts::MemStore;
use crate::output::clipboard::FakeClipboard;
use crate::output::typer::{FocusProbe, Typer};
use crate::secret::Secret;
use crate::service::core::{Core, Deps};
use crate::vault::Vault;
use crate::vault::fake::FakeProvider;
use crate::vault::provider::AccountRecord;

pub(super) const ON: &str = "[unlock.fingerprint]\nenable = true\n";
const KEY: &str = "key:a@x";

struct NoType;
impl Typer for NoType {
    fn text(&self, _: &Secret) -> anyhow::Result<()> {
        Ok(())
    }
    fn key(&self, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
}
struct NoFocus;
impl FocusProbe for NoFocus {
    fn focused(&self) -> Option<String> {
        None
    }
}

pub(super) async fn core(toml: &str, reader: Arc<Driven>, keyring: bool) -> Arc<Core> {
    let store = Arc::new(MemStore::default());
    store.put(AccountRecord {
        name: "personal".into(),
        server: "http://127.0.0.1:1".into(),
        email: "a@x".into(),
        user_key: "pw:pw-a".into(),
        pin: Some("pin:2468".into()),
        ..Default::default()
    });
    let ring = spectra_secret::FakeStore::default();
    if keyring {
        use spectra_secret::SecretStore;
        ring.set(&crate::service::core::keyring_key("personal"), KEY)
            .await
            .unwrap();
    }
    Core::new(
        Vault::load(store).unwrap(),
        parse_vault_toml(toml).unwrap(),
        Deps {
            provider: Arc::new(FakeProvider::default().with_user("a@x", "pw-a", "[]")),
            clipboard: Arc::new(FakeClipboard::default()),
            typer: Arc::new(NoType),
            focus: Arc::new(NoFocus),
            keyring: Arc::new(ring),
            sheets_app: Arc::new(crate::service::sheets::NoSheetsApp),
            reader,
        },
    )
}

fn open(core: &Core) -> bool {
    core.vault.lock().unwrap().is_open("personal")
}

fn held(core: &Core) -> bool {
    core.fingers.lock().unwrap().has("personal")
}

/// The next unlock sheet: its id and finger state.
pub(super) async fn next_unlock(
    rx: &mut broadcast::Receiver<ServerMsg>,
    seen: &mut Vec<String>,
) -> (u64, Option<FingerState>) {
    loop {
        let m = spectra_rt::time::timeout(Duration::from_secs(5), rx.recv())
            .await
            .expect("a sheet in time")
            .unwrap();
        seen.push(line(&m));
        if let ServerMsg::Sheet {
            id,
            sheet: Sheet::Unlock { finger, .. },
        } = m
        {
            return (id, finger.map(|f| f.state));
        }
    }
}

#[spectra_rt::test]
async fn held_only_after_an_interactive_unlock_and_only_when_on() {
    let r = Arc::new(Driven::default());
    let c = core("", r.clone(), false).await;
    c.unlock("personal", Secret::text("pw-a".into()), Method::Password)
        .await
        .unwrap();
    assert!(!held(&c), "off by default");
    assert!(c.finger_offer("personal").is_none());

    let c = core(&format!("[unlock]\nkeyring = true\n{ON}"), r.clone(), true).await;
    c.unlock("personal", Secret::text(String::new()), Method::Password)
        .await
        .unwrap();
    assert!(open(&c) && !held(&c), "a keyring unlock keeps nothing");
    let f = c.finger_offer("personal").unwrap();
    assert_eq!(
        (f.state, f.why.as_str(), f.max_age_h),
        (FingerState::NeedsUnlock, "restart", 24)
    );

    c.lock(None, "test");
    c.unlock("personal", Secret::text("2468".into()), Method::Pin)
        .await
        .unwrap();
    assert!(held(&c), "a PIN unlock keeps it");
    assert!(
        c.unlock("personal", Secret::text(KEY.into()), Method::Fingerprint)
            .await
            .is_err(),
        "a client can't claim a finger"
    );
}

#[spectra_rt::test]
async fn a_match_on_vk1_opens_from_the_held_key() {
    let r = Arc::new(Driven::default());
    let c = core(ON, r.clone(), false).await;
    c.unlock("personal", Secret::text("pw-a".into()), Method::Password)
        .await
        .unwrap();
    c.lock(None, "test");
    assert!(held(&c) && !open(&c), "locked, the key still held");
    let mut rx = c.sheets.subscribe();
    let mut seen = Vec::new();
    let c2 = c.clone();
    let t = spectra_rt::spawn(async move { c2.unlock_with_sheet(Some("personal"), "test").await });
    let (_, f) = next_unlock(&mut rx, &mut seen).await;
    assert_eq!(f, Some(FingerState::Waiting));
    r.send(Event::Reading);
    assert_eq!(
        next_unlock(&mut rx, &mut seen).await.1,
        Some(FingerState::Reading)
    );
    r.send(Event::Matched);
    assert_eq!(
        next_unlock(&mut rx, &mut seen).await.1,
        Some(FingerState::Matched)
    );
    t.await.unwrap().unwrap();
    assert!(open(&c) && held(&c));
    assert!(r.ended(1).await, "the run ended");
    seen.push(line(&ServerMsg::State {
        vault: Box::new(c.state.borrow().clone()),
    }));
    assert!(
        seen.iter().all(|l| !l.contains(KEY)),
        "the key never goes out"
    );
}

#[spectra_rt::test]
async fn three_no_matches_drop_the_key_then_the_pin_keeps_it_again() {
    let r = Arc::new(Driven::default());
    let c = core(ON, r.clone(), false).await;
    c.unlock("personal", Secret::text("pw-a".into()), Method::Password)
        .await
        .unwrap();
    c.lock(None, "test");
    let mut rx = c.sheets.subscribe();
    let mut seen = Vec::new();
    let c2 = c.clone();
    let t = spectra_rt::spawn(async move { c2.unlock_with_sheet(Some("personal"), "test").await });
    let (id, _) = next_unlock(&mut rx, &mut seen).await;
    for want in [FingerState::NoMatch, FingerState::NoMatch, FingerState::Off] {
        r.send(Event::NoMatch);
        assert_eq!(next_unlock(&mut rx, &mut seen).await.1, Some(want));
    }
    assert!(!held(&c), "gone after three");
    assert_eq!(c.fingers.lock().unwrap().why("personal"), Why::Tries);
    assert!(r.ended(1).await, "the reader stopped");
    // The sheet's own "fingerprint" word opens nothing.
    c.sheet_answer(
        id,
        Answer {
            ok: true,
            method: Method::Fingerprint,
            ..Default::default()
        },
    );
    let (id, f) = next_unlock(&mut rx, &mut seen).await;
    assert_eq!(f, Some(FingerState::Off));
    assert!(!open(&c));
    c.sheet_answer(
        id,
        Answer {
            ok: true,
            secret: "2468".into(),
            method: Method::Pin,
            ..Default::default()
        },
    );
    t.await.unwrap().unwrap();
    assert!(open(&c) && held(&c), "the PIN keeps it again");
    assert_eq!(c.fingers.lock().unwrap().tries_left("personal"), 3);
}

#[spectra_rt::test]
async fn lock_keeps_it_lock_with_forget_drops_it() {
    let r = Arc::new(Driven::default());
    let c = core(ON, r, false).await;
    c.unlock("personal", Secret::text("pw-a".into()), Method::Password)
        .await
        .unwrap();
    let (tx, _rx) = spectra_rt::sync::mpsc::unbounded_channel();
    c.handle(
        ClientMsg::Lock {
            account: None,
            forget: false,
        },
        tx.clone(),
    )
    .await;
    assert!(!open(&c) && held(&c));
    c.handle(
        ClientMsg::Lock {
            account: Some("personal".into()),
            forget: true,
        },
        tx,
    )
    .await;
    assert!(!held(&c));
    let f = c.finger_offer("personal").unwrap();
    assert_eq!(
        (f.state, f.why.as_str()),
        (FingerState::NeedsUnlock, "forgotten")
    );
}

#[spectra_rt::test]
async fn no_key_held_says_so_and_runs_no_reader() {
    let r = Arc::new(Driven::default());
    let c = core(ON, r.clone(), false).await;
    let mut rx = c.sheets.subscribe();
    let mut seen = Vec::new();
    let c2 = c.clone();
    let t = spectra_rt::spawn(async move { c2.unlock_with_sheet(Some("personal"), "test").await });
    let (id, f) = next_unlock(&mut rx, &mut seen).await;
    assert_eq!(f, Some(FingerState::NeedsUnlock));
    assert_eq!(*r.runs.lock().unwrap(), 0, "no reader without a key");
    c.sheet_answer(id, Answer::default());
    assert!(t.await.unwrap().is_err(), "cancelled");
}
