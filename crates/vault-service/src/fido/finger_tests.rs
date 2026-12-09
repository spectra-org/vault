//! PK1 with the finger (FV2, decision 171): with `verify = "always"` and
//! fingerprint unlock on, an account unlocked with its master password
//! this run may verify a passkey sign-in with a finger. The service runs
//! the reader; a no-match shows the tries left; the sheet's "fingerprint"
//! answer counts only after the service saw the match; the reply has UV.

use std::sync::Arc;
use std::time::Duration;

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

#[spectra_rt::test]
async fn a_finger_verifies_a_passkey_sign_in() {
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
    let lst = listener.clone();
    let host = Arc::new(
        spectra_rt::spawn_blocking(move || Host::accept(&lst))
            .await
            .unwrap(),
    );

    // Register while locked: the master password (keeps the key), then PN1
    // verified with it.
    let job = ctap(&host, command::MAKE_CREDENTIAL, make_params(None));
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "unlock", "{s}");
    assert_eq!(s["finger"]["state"], "needs_unlock", "{s}");
    answer(&mut sw, id, r#","secret":"pw-a""#).await;
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "passkey_save", "{s}");
    answer(&mut sw, id, r#","choice":"personal:1","secret":"pw-a""#).await;
    let (st, body, _) = job.await.unwrap();
    assert_eq!(st, 0, "makeCredential");
    let v = spectra_vault_fido::cbor::decode(&body).unwrap();
    let m = spectra_vault_fido::cbor::Map::of(&v).unwrap();
    let auth = spectra_vault_fido::cred::AuthData::parse(
        spectra_vault_fido::cbor::as_bytes(m.int_key(2).unwrap()).unwrap(),
    )
    .unwrap();
    let att = auth.attested.unwrap();
    let vk = att.public_key.verifying_key().unwrap();
    let cred_id = att.cred_id.clone();

    // Sign in: PK1 waits for a finger.
    let job = ctap(&host, command::GET_ASSERTION, get_params(None, true));
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "passkey", "{s}");
    assert_eq!(s["finger"]["state"], "waiting", "{s}");
    assert!(reader.started(1).await);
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
    assert!(reader.ended(1).await, "the reader was released");
}
