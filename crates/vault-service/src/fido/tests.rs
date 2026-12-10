//! The passkey runtime end to end on fakes (105 phase 3): the real service
//! on a temp socket with the fake provider, a fake helper (seqpacket pair),
//! the host side of CTAPHID, and a test sheets client. A locked vault
//! unlocks through the sheet, makeCredential saves onto the RP's login,
//! getAssertion signs (checked with p256), excludeList, cancel, a silent
//! probe, and a sign-in after a lock (the passkey comes from the cache).

use std::sync::Arc;
use std::time::Duration;

use ciborium::value::Value;
use p256::ecdsa::{Signature, signature::Verifier};
use serde_json::Value as Json;
use spectra_rt::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, NextLine};
use spectra_rt::net::UnixStream;
use spectra_vault_core::config::Source;
use spectra_vault_fido::cbor::{Map, as_bytes, int, text};
use spectra_vault_fido::cred::{AuthData, flags, rp_id_hash};
use spectra_vault_fido::ctap2::command;
use spectra_vault_fido::hid::cmd;
use spectra_vault_fido::pin::Protocol;
use spectra_vault_fido::pin::crypto::KeyAgreement;

use super::test_host::{Host, listen};
use crate::accounts::MemStore;
use crate::output::clipboard::FakeClipboard;
use crate::output::typer::{FocusProbe, Typer};
use crate::secret::Secret;
use crate::service::{Deps, Opts, serve, sheets};
use crate::vault::fake::FakeProvider;
use crate::vault::provider::AccountRecord;

pub(super) struct NoType;
impl Typer for NoType {
    fn text(&self, _: &Secret) -> anyhow::Result<()> {
        Ok(())
    }
    fn key(&self, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
}
pub(super) struct NoFocus;
impl FocusProbe for NoFocus {
    fn focused(&self) -> Option<String> {
        None
    }
}

pub(super) const ITEMS: &str = r#"[{"id":"1","name":"Example","username":"alice","password":"pw","uris":["https://example.org/login"]},
{"id":"2","name":"Other","username":"bob","uris":["https://other.test"]}]"#;

pub(super) type Rd = Lines<BufReader<UnixStream>>;

pub(super) async fn until(lines: &mut Rd, want: &str) -> String {
    loop {
        let l = lines.next_line().await.unwrap().expect("open");
        if l.contains(want) {
            return l;
        }
    }
}

pub(super) async fn send(w: &mut UnixStream, s: &str) {
    w.write_all(format!("{s}\n").as_bytes()).await.unwrap();
}

pub(super) async fn connect(sock: &std::path::Path) -> (Rd, UnixStream) {
    for _ in 0..100 {
        if let Ok(c) = UnixStream::connect(sock).await {
            return (BufReader::new(c.clone()).lines(), c);
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the service listens");
}

/// The next sheet: its id and JSON.
pub(super) async fn sheet(sl: &mut Rd) -> (u64, Json) {
    let s = until(sl, "\"type\":\"sheet\"").await;
    let v: Json = serde_json::from_str(&s).unwrap();
    (v["id"].as_u64().unwrap(), v)
}

pub(super) async fn answer(sw: &mut UnixStream, id: u64, rest: &str) {
    send(
        sw,
        &format!(r#"{{"type":"sheet_answer","id":{id},"ok":true{rest}}}"#),
    )
    .await;
}

pub(super) fn make_params(exclude: Option<&[u8]>) -> Value {
    let mut m = vec![
        (int(1), Value::Bytes(vec![0xc1; 32])),
        (
            int(2),
            Value::Map(vec![
                (text("id"), text("example.org")),
                (text("name"), text("Example")),
            ]),
        ),
        (
            int(3),
            Value::Map(vec![
                (text("id"), Value::Bytes(vec![0x42; 16])),
                (text("name"), text("alice@example.org")),
            ]),
        ),
        (
            int(4),
            Value::Array(vec![Value::Map(vec![
                (text("alg"), int(-7)),
                (text("type"), text("public-key")),
            ])]),
        ),
        (int(7), Value::Map(vec![(text("rk"), Value::Bool(true))])),
    ];
    if let Some(id) = exclude {
        m.push((
            int(5),
            Value::Array(vec![Value::Map(vec![
                (text("id"), Value::Bytes(id.to_vec())),
                (text("type"), text("public-key")),
            ])]),
        ));
    }
    Value::Map(m)
}

pub(super) fn get_params(allow: Option<&[u8]>, up: bool) -> Value {
    let mut m = vec![
        (int(1), text("example.org")),
        (int(2), Value::Bytes(vec![0xd2; 32])),
    ];
    if let Some(id) = allow {
        m.push((
            int(3),
            Value::Array(vec![Value::Map(vec![
                (text("id"), Value::Bytes(id.to_vec())),
                (text("type"), text("public-key")),
            ])]),
        ));
    }
    if !up {
        m.push((int(5), Value::Map(vec![(text("up"), Value::Bool(false))])));
    }
    Value::Map(m)
}

type Blocking<T> = spectra_rt::JoinHandle<T>;

pub(super) fn ctap(h: &Arc<Host>, c: u8, p: Value) -> Blocking<(u8, Vec<u8>, usize)> {
    let h = h.clone();
    spectra_rt::spawn_blocking(move || h.ctap(c, Some(p)))
}

/// Checks an assertion reply against the attested key; returns its flags.
pub(super) fn check_assertion(body: &[u8], vk: &p256::ecdsa::VerifyingKey, cred_id: &[u8]) -> u8 {
    let v = spectra_vault_fido::cbor::decode(body).unwrap();
    let m = Map::of(&v).unwrap();
    let cred = Map::of(m.int_key(1).unwrap()).unwrap();
    assert_eq!(as_bytes(cred.text_key("id").unwrap()).unwrap(), cred_id);
    let auth = as_bytes(m.int_key(2).unwrap()).unwrap();
    let sig = Signature::from_der(as_bytes(m.int_key(3).unwrap()).unwrap()).unwrap();
    let mut signed = auth.to_vec();
    signed.extend_from_slice(&[0xd2; 32]);
    vk.verify(&signed, &sig).expect("a valid ES256 signature");
    let a = AuthData::parse(auth).unwrap();
    assert_eq!(a.rp_id_hash, rp_id_hash("example.org"));
    a.flags
}

#[spectra_rt::test]
async fn register_sign_in_exclude_cancel_and_relock() {
    let t = tempfile::tempdir().unwrap();
    let sock = t.path().join("s-vault");
    let helper = t.path().join("helper.sock");
    let listener = Arc::new(listen(&helper));
    let cfg = t.path().join("vault.toml");
    std::fs::write(
        &cfg,
        format!(
            "[passkeys]\nenable = true\nsocket = \"{}\"\n",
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
    let server = provider.server.clone();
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
                reader: Arc::new(crate::fingerprint::NoReader),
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
    let (mut l, mut w) = connect(&sock).await;
    send(&mut w, r#"{"type":"hello","client":"cli"}"#).await;
    until(&mut l, "\"type\":\"state\"").await;
    let lst = listener.clone();
    let host = Arc::new(
        spectra_rt::spawn_blocking(move || Host::accept(&lst))
            .await
            .unwrap(),
    );
    let h = host.clone();
    let (st, _, _) = spectra_rt::spawn_blocking(move || h.ctap(command::GET_INFO, None))
        .await
        .unwrap();
    assert_eq!(st, 0, "getInfo");

    // makeCredential while locked: the unlock sheet first, then PN1.
    let job = ctap(&host, command::MAKE_CREDENTIAL, make_params(None));
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "unlock", "{s}");
    assert!(s["reason"].as_str().unwrap().contains("example.org"), "{s}");
    answer(&mut sw, id, r#","secret":"pw-a""#).await;
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "passkey_save", "{s}");
    assert_eq!(s["targets"].as_array().unwrap().len(), 1, "{s}");
    assert_eq!(s["targets"][0]["id"], "personal:1");
    assert_eq!(s["accounts"], serde_json::json!(["personal"]));
    spectra_rt::time::sleep(Duration::from_millis(300)).await;
    answer(&mut sw, id, r#","choice":"personal:1""#).await;
    let (st, body, ka) = job.await.unwrap();
    assert_eq!(st, 0, "makeCredential");
    assert!(ka >= 2, "keepalives while the sheet was up ({ka})");
    let v = spectra_vault_fido::cbor::decode(&body).unwrap();
    let auth =
        AuthData::parse(as_bytes(Map::of(&v).unwrap().int_key(2).unwrap()).unwrap()).unwrap();
    assert_eq!(auth.flags, flags::UP | flags::UV | flags::BE | flags::BS);
    let att = auth.attested.unwrap();
    let vk = att.public_key.verifying_key().unwrap();
    let cred_id = att.cred_id.clone();
    {
        let s = server.lock().unwrap();
        let items = &s.users["a@x"].1;
        assert!(items.contains("\"rp_id\":\"example.org\""), "{items}");
    }

    // getAssertion (discoverable): PK1 lists it; the signature checks out.
    let job = ctap(&host, command::GET_ASSERTION, get_params(None, true));
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "passkey", "{s}");
    let choice = s["choices"][0]["id"].as_str().unwrap().to_string();
    assert!(choice.starts_with("personal:1:"), "{choice}");
    assert_eq!(s["choices"][0]["user"], "alice@example.org");
    answer(&mut sw, id, &format!(r#","choice":"{choice}""#)).await;
    let (st, body, _) = job.await.unwrap();
    assert_eq!(st, 0, "getAssertion");
    let f = check_assertion(&body, &vk, &cred_id);
    assert_eq!(f, flags::UP | flags::UV | flags::BE | flags::BS);

    // A silent probe (up = false) never asks.
    let (st, body, _) = ctap(
        &host,
        command::GET_ASSERTION,
        get_params(Some(&cred_id), false),
    )
    .await
    .unwrap();
    assert_eq!(st, 0, "silent probe");
    assert_eq!(check_assertion(&body, &vk, &cred_id) & flags::UP, 0);

    // excludeList: refused after the user saw the sheet.
    let job = ctap(&host, command::MAKE_CREDENTIAL, make_params(Some(&cred_id)));
    let (id, s) = sheet(&mut sl).await;
    assert!(s["error"].as_str().unwrap().contains("already"), "{s}");
    answer(&mut sw, id, "").await;
    assert_eq!(job.await.unwrap().0, 0x19, "CREDENTIAL_EXCLUDED");

    // CANCEL while the sheet is up: KEEPALIVE_CANCEL, the sheet goes.
    let job = ctap(&host, command::GET_ASSERTION, get_params(None, true));
    let (id, _) = sheet(&mut sl).await;
    host.send_raw(cmd::CANCEL, &[]);
    assert_eq!(job.await.unwrap().0, 0x2d, "KEEPALIVE_CANCEL");
    until(&mut sl, &format!("\"type\":\"sheet_gone\",\"id\":{id}")).await;

    // Locked again: unlock, then the passkey from the cache signs.
    send(&mut w, r#"{"type":"lock"}"#).await;
    until(&mut l, "\"status\":\"locked\"").await;
    let job = ctap(
        &host,
        command::GET_ASSERTION,
        get_params(Some(&cred_id), true),
    );
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "unlock", "{s}");
    answer(&mut sw, id, r#","secret":"pw-a""#).await;
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "passkey", "{s}");
    answer(&mut sw, id, &format!(r#","choice":"{choice}""#)).await;
    let (st, body, _) = job.await.unwrap();
    assert_eq!(st, 0);
    check_assertion(&body, &vk, &cred_id);

    // An allowList naming none of ours (everything open): NO_CREDENTIALS at
    // once, no sheet (teams-for-linux tries the RP's list one by one).
    let (st, _, _) = ctap(
        &host,
        command::GET_ASSERTION,
        get_params(Some(&[9; 16]), true),
    )
    .await
    .unwrap();
    assert_eq!(st, 0x2e, "NO_CREDENTIALS");

    // TW1: the master password that opened the vault is the key's PIN.
    let wrong = pin_token(&host, b"not-it").await;
    assert_eq!(wrong.0, 0x31, "PIN_INVALID");
    let (st, token) = pin_token(&host, b"pw-a").await;
    assert_eq!(st, 0, "getPINToken");
    // Credential management lists it with its user id (fido2-token -L -k).
    let params = Value::Map(vec![(
        int(1),
        Value::Bytes(rp_id_hash("example.org").to_vec()),
    )]);
    let mut msg = vec![0x04];
    msg.extend(spectra_vault_fido::cbor::encode(&params));
    let auth = Protocol::Two.authenticate(&token, &msg);
    let req = Value::Map(vec![
        (int(1), int(4)),
        (int(2), params),
        (int(3), int(2)),
        (int(4), Value::Bytes(auth)),
    ]);
    let (st, body, _) = ctap(&host, 0x0A, req).await.unwrap();
    assert_eq!(st, 0, "enumerateCredentialsBegin");
    let v = spectra_vault_fido::cbor::decode(&body).unwrap();
    let m = Map::of(&v).unwrap();
    let user = Map::of(m.int_key(6).unwrap()).unwrap();
    assert_eq!(as_bytes(user.text_key("id").unwrap()).unwrap(), &[0x42; 16]);
    let cred = Map::of(m.int_key(7).unwrap()).unwrap();
    assert_eq!(as_bytes(cred.text_key("id").unwrap()).unwrap(), cred_id);
    let bad = Value::Map(vec![
        (int(1), int(2)),
        (int(3), int(2)),
        (int(4), Value::Bytes(vec![0; 32])),
    ]);
    assert_eq!(
        ctap(&host, 0x0A, bad).await.unwrap().0,
        0x33,
        "PIN_AUTH_INVALID"
    );
    // getAssertion with pinAuth (fido2-assert -v): the sheet still asks.
    let mut p = get_params(Some(&cred_id), true);
    if let Value::Map(e) = &mut p {
        e.push((
            int(6),
            Value::Bytes(Protocol::Two.authenticate(&token, &[0xd2; 32])),
        ));
        e.push((int(7), int(2)));
    }
    let job = ctap(&host, command::GET_ASSERTION, p);
    let (id, s) = sheet(&mut sl).await;
    assert_eq!(s["kind"], "passkey", "{s}");
    answer(&mut sw, id, &format!(r#","choice":"{choice}""#)).await;
    let (st, body, _) = job.await.unwrap();
    assert_eq!(st, 0);
    assert_eq!(
        check_assertion(&body, &vk, &cred_id),
        flags::UP | flags::UV | flags::BE | flags::BS
    );
}

/// getKeyAgreement + getPINToken (protocol 2) with `pin`; the token on success.
pub(super) async fn pin_token(host: &Arc<Host>, pin: &[u8]) -> (u8, Vec<u8>) {
    let (st, body, _) = ctap(
        host,
        command::CLIENT_PIN,
        Value::Map(vec![(int(1), int(2)), (int(2), int(2))]),
    )
    .await
    .unwrap();
    assert_eq!(st, 0, "getKeyAgreement");
    let v = spectra_vault_fido::cbor::decode(&body).unwrap();
    let ours = Map::of(&v).unwrap().int_key(1).unwrap().clone();
    let platform = KeyAgreement::generate();
    let shared = platform.shared(Protocol::Two, &ours).unwrap();
    let hash: [u8; 16] = {
        use sha2::Digest;
        sha2::Sha256::digest(pin)[..16].try_into().unwrap()
    };
    let req = Value::Map(vec![
        (int(1), int(2)),
        (int(2), int(5)),
        (int(3), platform.cose()),
        (int(6), Value::Bytes(shared.encrypt(&hash).unwrap())),
    ]);
    let (st, body, _) = ctap(host, command::CLIENT_PIN, req).await.unwrap();
    if st != 0 {
        return (st, Vec::new());
    }
    let v = spectra_vault_fido::cbor::decode(&body).unwrap();
    let enc = as_bytes(Map::of(&v).unwrap().int_key(2).unwrap()).unwrap();
    (st, shared.decrypt(enc).unwrap())
}
