//! PK1 and PN1 with the finger (FV2, decision 171): with `verify =
//! "always"` and fingerprint unlock on, an account unlocked with its master
//! password this run may verify a passkey sign-in or save with a finger.
//! The service runs the reader; a no-match shows the tries left; the
//! sheet's "fingerprint" answer counts only after the service saw the
//! match; the reply has UV. TW1 never offers the finger: its PIN is
//! compared with a typed secret.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use spectra_rt::net::UnixStream;
use spectra_vault_core::config::Source;
use spectra_vault_fido::cred::flags;
use spectra_vault_fido::ctap2::command;

use super::test_host::{Host, listen};
use super::tests::*;
use crate::accounts::MemStore;
use crate::fingerprint::Event;
use crate::fingerprint::driven::Driven;
use crate::output::clipboard::FakeClipboard;
use crate::service::{Deps, Opts, serve, sheets};
use crate::vault::fake::FakeProvider;
use crate::vault::provider::AccountRecord;

/// The service with passkeys (`verify = "always"`) and the finger on, a
/// sheets client and the host side of the helper.
struct Rig {
    _t: tempfile::TempDir,
    sock: PathBuf,
    sl: Rd,
    sw: UnixStream,
    host: Arc<Host>,
    reader: Arc<Driven>,
}

async fn rig() -> Rig {
    let t = tempfile::tempdir().unwrap();
    let sock = t.path().join("s-vault");
    let helper = t.path().join("helper.sock");
    let listener = Arc::new(listen(&helper));
    let cfg = t.path().join("vault.toml");
    std::fs::write(
        &cfg,
        format!(
            "[passkeys]\nenable = true\nverify = \"always\"\nsocket = \"{}\"\n[unlock.fingerprint]\nenable = true\n",
            helper.display()
        ),
    )
    .unwrap();
    let src = Source::App(cfg);
    let store = Arc::new(MemStore::default());
    store.put(AccountRecord {
        name: "personal".into(),
        server: "http://127.0.0.1:1".into(),
        email: "a@x".into(),
        user_key: "pw:pw-a".into(),
        ..Default::default()
    });
    store
        .caches
        .lock()
        .unwrap()
        .insert("personal".into(), ITEMS.into());
    let provider = FakeProvider::default().with_user("a@x", "pw-a", ITEMS);
    let reader = Arc::new(Driven::default());
    let r2 = reader.clone();
    let s2 = sock.clone();
    std::thread::spawn(move || {
        let o = Opts {
            socket: s2,
            ssh_socket: None,
            store,
            deps: Deps {
                provider: Arc::new(provider),
                clipboard: Arc::new(FakeClipboard::default()),
                typer: Arc::new(NoType),
                focus: Arc::new(NoFocus),
                keyring: Arc::new(spectra_secret::FakeStore::default()),
                sheets_app: Arc::new(sheets::NoSheetsApp),
                reader: r2,
            },
            source: Box::new(move || src.clone()),
            shutdown: Box::pin(std::future::pending()),
            session: false,
        };
        let _ = spectra_rt::block_on(serve(o));
    });
    let (mut sl, mut sw) = connect(&sock).await;
    send(&mut sw, r#"{"type":"hello","client":"sheets"}"#).await;
    until(&mut sl, "\"type\":\"state\"").await;
    let host = Arc::new(
        spectra_rt::spawn_blocking(move || Host::accept(&listener))
            .await
            .unwrap(),
    );
    Rig {
        _t: t,
        sock,
        sl,
        sw,
        host,
        reader,
    }
}

/// The public key and credential id of a makeCredential reply.
fn attested(body: &[u8]) -> (p256::ecdsa::VerifyingKey, Vec<u8>) {
    let v = spectra_vault_fido::cbor::decode(body).unwrap();
    let m = spectra_vault_fido::cbor::Map::of(&v).unwrap();
    let auth = spectra_vault_fido::cred::AuthData::parse(
        spectra_vault_fido::cbor::as_bytes(m.int_key(2).unwrap()).unwrap(),
    )
    .unwrap();
    let att = auth.attested.unwrap();
    (att.public_key.verifying_key().unwrap(), att.cred_id.clone())
}

#[spectra_rt::test]
async fn a_finger_verifies_a_passkey_sign_in() {
    let Rig {
        _t,
        mut sl,
        mut sw,
        host,
        reader,
        ..
    } = rig().await;

    // Register while locked: the master password (keeps the key), then PN1
    // verified with it (typing still works beside the finger).
    let job = ctap(&host, command::MAKE_CREDENTIAL, make_params(None));
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "unlock", "{s}");
    assert_eq!(s["finger"]["state"], "needs_unlock", "{s}");
    answer(&mut sw, id, r#","secret":"pw-a""#).await;
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "passkey_save", "{s}");
    assert_eq!(s["finger"]["state"], "waiting", "{s}");
    answer(&mut sw, id, r#","choice":"personal:1","secret":"pw-a""#).await;
    let (st, body, _) = job.await.unwrap();
    assert_eq!(st, 0, "makeCredential");
    let (vk, cred_id) = attested(&body);
    assert!(reader.ended(1).await, "PN1's reader released");

    // Sign in: PK1 waits for a finger.
    let job = ctap(&host, command::GET_ASSERTION, get_params(None, true));
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "passkey", "{s}");
    assert_eq!(s["finger"]["state"], "waiting", "{s}");
    assert!(reader.started(2).await);
    let choice = s["choices"][0]["id"].as_str().unwrap().to_string();
    // The sheet's word alone counts for nothing.
    answer(
        &mut sw,
        id,
        &format!(r#","choice":"{choice}","method":"fingerprint""#),
    )
    .await;
    let (id, s) = sheet(&mut sl).await;
    assert!(s["error"].as_str().unwrap().contains("PIN"), "{s}");
    reader.send(Event::NoMatch);
    let (_, s) = sheet(&mut sl).await;
    assert_eq!(s["finger"]["state"], "no_match", "{s}");
    assert_eq!(s["finger"]["tries_left"], 2, "{s}");
    reader.send(Event::Matched);
    let (_, s) = sheet(&mut sl).await;
    assert_eq!(s["finger"]["state"], "matched", "{s}");
    spectra_rt::time::sleep(Duration::from_millis(50)).await;
    answer(
        &mut sw,
        id,
        &format!(r#","choice":"{choice}","method":"fingerprint""#),
    )
    .await;
    let (st, body, _) = job.await.unwrap();
    assert_eq!(st, 0, "getAssertion");
    let f = check_assertion(&body, &vk, &cred_id);
    assert_eq!(f & flags::UV, flags::UV, "verified by the finger");
    assert!(reader.ended(2).await, "the reader was released");
}

#[spectra_rt::test]
async fn a_finger_verifies_saving_a_passkey() {
    let Rig {
        _t,
        mut sl,
        mut sw,
        host,
        reader,
        ..
    } = rig().await;
    let job = ctap(&host, command::MAKE_CREDENTIAL, make_params(None));
    let (id, _) = sheet(&mut sl).await;
    answer(&mut sw, id, r#","secret":"pw-a""#).await;

    // PN1 opens on the finger.
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "passkey_save", "{s}");
    assert_eq!(s["finger"]["state"], "waiting", "{s}");
    assert_eq!(s["finger"]["tries_left"], 3, "{s}");
    assert!(reader.started(1).await);
    // Before any match the sheet's word is refused.
    answer(
        &mut sw,
        id,
        r#","choice":"personal:1","method":"fingerprint""#,
    )
    .await;
    let (id, s) = sheet(&mut sl).await;
    assert!(s["error"].as_str().unwrap().contains("PIN"), "{s}");
    reader.send(Event::Reading);
    let (_, s) = sheet(&mut sl).await;
    assert_eq!(s["finger"]["state"], "reading", "{s}");
    reader.send(Event::Matched);
    let (_, s) = sheet(&mut sl).await;
    assert_eq!(s["finger"]["state"], "matched", "{s}");
    answer(
        &mut sw,
        id,
        r#","choice":"personal:1","method":"fingerprint""#,
    )
    .await;
    let (st, body, _) = job.await.unwrap();
    assert_eq!(st, 0, "makeCredential");
    let (_, cred_id) = attested(&body);
    assert!(!cred_id.is_empty());
    assert!(reader.ended(1).await, "the reader was released");
}

#[spectra_rt::test]
async fn the_security_key_pin_never_takes_a_finger() {
    let Rig {
        _t,
        sock,
        mut sl,
        mut sw,
        host,
        reader,
        ..
    } = rig().await;
    // Unlocked with the master password: a key is held.
    let job = ctap(&host, command::MAKE_CREDENTIAL, make_params(None));
    let (id, _) = sheet(&mut sl).await;
    answer(&mut sw, id, r#","secret":"pw-a""#).await;
    let (id, _) = sheet(&mut sl).await;
    answer(&mut sw, id, r#","choice":"personal:1","secret":"pw-a""#).await;
    assert_eq!(job.await.unwrap().0, 0);
    let (mut l, mut w) = connect(&sock).await;
    send(&mut w, r#"{"type":"hello","client":"cli"}"#).await;
    send(&mut w, r#"{"type":"lock"}"#).await;
    until(&mut l, "\"status\":\"locked\"").await;
    let runs = *reader.runs.lock().unwrap();

    // TW1 needs a typed secret to compare the PIN with: no finger.
    let h = host.clone();
    let job = spectra_rt::spawn(async move { pin_token(&h, b"pw-a").await });
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "unlock", "{s}");
    assert!(s.get("finger").is_none(), "{s}");
    spectra_rt::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(*reader.runs.lock().unwrap(), runs, "no reader run");
    answer(&mut sw, id, r#","secret":"pw-a""#).await;
    let (st, token) = job.await.unwrap();
    assert_eq!(st, 0, "the PIN matches the typed master password");
    assert!(!token.is_empty());
}
