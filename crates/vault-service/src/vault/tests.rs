use std::sync::Arc;

use spectra_vault_core::model::{Field, Status};

use super::fake::FakeProvider;
use super::provider::{LoginOutcome, LoginRequest, Proof, VaultProvider};
use super::*;
use crate::accounts::MemStore;

const ITEMS: &str = r#"[
  {"id":"1","name":"Forge","username":"alice","password":"s3cret","totp":"JBSWY3DPEHPK3PXP","uris":["app://org.gnome.Forge"]},
  {"id":"2","name":"Mail","username":"alice@x","password":"m4il","uris":["https://mail.example.org"]},
  {"id":"3","name":"git key","kind":"ssh_key","ssh_private":"-----BEGIN OPENSSH PRIVATE KEY-----","ssh_public":"ssh-ed25519 AAAA me"}
]"#;

fn login(p: &FakeProvider, name: &str, email: &str, pw: &str) -> (AccountRecord, Box<dyn Session>) {
    let r = p
        .login(&LoginRequest {
            name: name.into(),
            server: "http://127.0.0.1:1".into(),
            email: email.into(),
            password: Secret::text(pw.into()),
            device_id: "d".into(),
            factor: None,
            device_otp: None,
        })
        .unwrap();
    match r {
        LoginOutcome::Done(rec, s) => (*rec, s),
        _ => panic!("no login"),
    }
}

fn synced(v: &mut Vault, name: &str) {
    let (mut s, mut rec, g) = v.take_session(name).unwrap();
    let r = s.sync(&mut rec);
    v.synced(name, g, s, rec, r).unwrap();
}

#[test]
fn login_sync_search_lock_unlock() {
    let p = FakeProvider::default()
        .with_user("a@x", "pw-a", ITEMS)
        .with_user(
            "b@x",
            "pw-b",
            r#"[{"id":"9","name":"Tracker","username":"bob","password":"t"}]"#,
        );
    let store = Arc::new(MemStore::default());
    let mut v = Vault::load(store.clone()).unwrap();
    let (rec, s) = login(&p, "personal", "a@x", "pw-a");
    v.add(rec, s).unwrap();
    let (rec, s) = login(&p, "work", "b@x", "pw-b");
    v.add(rec, s).unwrap();
    assert!(
        v.search("", "", false, 50).is_empty(),
        "nothing before the first sync"
    );
    synced(&mut v, "personal");
    synced(&mut v, "work");
    let rows = v.search("", "org.gnome.forge", false, 50);
    assert_eq!(rows[0].id, "personal:1");
    assert!(rows[0].matched && rows[0].has_totp);
    assert_eq!(rows.len(), 4);
    assert_eq!(
        v.secret("personal:1", Field::Password).unwrap().expose(),
        "s3cret"
    );
    assert_eq!(v.secret("work:9", Field::Username).unwrap().expose(), "bob");
    assert_eq!(
        v.secret("personal:1", Field::Totp).unwrap().expose().len(),
        6
    );
    assert!(v.secret("personal:2", Field::Totp).is_err());
    assert_eq!(v.ssh_keys().len(), 1);
    let info = v.info(false);
    assert_eq!(info[0].status, Status::Unlocked);
    assert_eq!(info[0].items, 3);
    assert_eq!(v.info(true)[0].email, "");

    // Lock: nothing left; unlock offline from the cache.
    assert!(v.lock(Some("personal")));
    assert!(v.secret("personal:1", Field::Password).is_err());
    assert_eq!(v.search("", "", false, 50).len(), 1);
    p.server.lock().unwrap().offline = true;
    let rec = v.record("personal").unwrap();
    assert!(
        p.unlock(&rec, Proof::Password(&Secret::text("nope".into())))
            .is_err()
    );
    let s = p
        .unlock(&rec, Proof::Password(&Secret::text("pw-a".into())))
        .unwrap();
    v.opened("personal", s).unwrap();
    assert_eq!(
        v.secret("personal:2", Field::Password).unwrap().expose(),
        "m4il"
    );

    // A failed sync keeps the items and says why.
    synced(&mut v, "personal");
    assert!(
        v.info(false)[0]
            .error
            .as_deref()
            .unwrap()
            .contains("offline")
    );
    assert_eq!(v.search("", "", false, 50).len(), 4);

    // Records survive a restart (the store); keys do not.
    let v2 = Vault::load(store).unwrap();
    assert_eq!(v2.names(), ["personal", "work"]);
    assert!(!v2.any_open());
}

#[test]
fn pin_and_keyring_unlock() {
    let p = FakeProvider::default().with_user("a@x", "pw", ITEMS);
    let mut v = Vault::load(Arc::new(MemStore::default())).unwrap();
    let (rec, s) = login(&p, "personal", "a@x", "pw");
    v.add(rec, s).unwrap();
    let wrapped = v
        .with_session("personal", |s, r| {
            s.wrap_pin(r, &Secret::text("1234".into()))
        })
        .unwrap()
        .unwrap();
    v.set_pin("personal", Some(wrapped)).unwrap();
    let key = v.with_session("personal", |s, _| s.user_key()).unwrap();
    v.lock(None);
    let rec = v.record("personal").unwrap();
    assert!(
        p.unlock(&rec, Proof::Pin(&Secret::text("0000".into())))
            .is_err()
    );
    assert!(
        p.unlock(&rec, Proof::Pin(&Secret::text("1234".into())))
            .is_ok()
    );
    assert!(p.unlock(&rec, Proof::UserKey(&key)).is_ok());
    assert!(v.info(false)[0].pin);
}

#[test]
fn a_lock_during_a_sync_wins() {
    let p = FakeProvider::default().with_user("a@x", "pw", ITEMS);
    let mut v = Vault::load(Arc::new(MemStore::default())).unwrap();
    let (rec, s) = login(&p, "personal", "a@x", "pw");
    v.add(rec, s).unwrap();
    let (mut s, mut rec, g) = v.take_session("personal").unwrap();
    let r = s.sync(&mut rec);
    v.lock(None);
    v.synced("personal", g, s, rec, r).unwrap();
    assert!(!v.any_open());
    assert!(v.remove("personal").unwrap());
    assert!(!v.remove("personal").unwrap());
}
