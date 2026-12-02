//! Live tests against a throwaway Vaultwarden on 127.0.0.1 (105). They run
//! when `SPECTRA_TEST_VAULTWARDEN` names a vaultwarden binary
//! (tools/vault-test/run.sh sets it), else they pass without doing anything.

use spectra_vault_core::model::ItemKind;

use super::testkit::{self, Vaultwarden};
use super::{Bitwarden, keys};
use crate::secret::Secret;
use crate::totp;
use crate::vault::provider::{Factor, LoginOutcome, LoginRequest, Proof, Session, VaultProvider};

fn req(server: &str, name: &str, email: &str, pw: &str) -> LoginRequest {
    LoginRequest {
        name: name.into(),
        server: server.into(),
        email: email.into(),
        password: Secret::text(pw.into()),
        device_id: format!("00000000-0000-4000-8000-{:012x}", name.len()),
        factor: None,
        device_otp: None,
    }
}

fn done(o: LoginOutcome) -> (crate::vault::provider::AccountRecord, Box<dyn Session>) {
    match o {
        LoginOutcome::Done(r, s) => (*r, s),
        LoginOutcome::SecondFactor(f) => panic!("2FA asked: {f:?}"),
        LoginOutcome::DeviceOtp => panic!("device OTP asked"),
    }
}

const SSH_PRIVATE: &str = include_str!("testdata/ed25519");
const SSH_PUBLIC: &str = include_str!("testdata/ed25519.pub");

#[test]
fn two_accounts_login_sync_unlock_pin_and_2fa() {
    let Some(vw) = Vaultwarden::start() else {
        eprintln!("SPECTRA_TEST_VAULTWARDEN not set: skipped");
        return;
    };
    let s = vw.url.as_str();
    testkit::register(s, "alice@test.local", "correct horse alice").unwrap();
    testkit::register(s, "bob@test.local", "correct horse bob").unwrap();
    let wa = testkit::writer(s, "alice@test.local", "correct horse alice").unwrap();
    wa.login(
        "Forge",
        "alice",
        "s3cret-a",
        "JBSWY3DPEHPK3PXP",
        &["app://org.gnome.Forge", "https://forge.test.local"],
        true,
    )
    .unwrap();
    wa.ssh_key("git key", SSH_PRIVATE, SSH_PUBLIC, "SHA256:test")
        .unwrap();
    wa.note("Wi-Fi", "the password is on the router").unwrap();
    let wb = testkit::writer(s, "bob@test.local", "correct horse bob").unwrap();
    wb.login(
        "Mail",
        "bob",
        "s3cret-b",
        "",
        &["https://mail.test.local"],
        false,
    )
    .unwrap();

    let bw = Bitwarden;
    assert!(
        bw.login(&req(s, "personal", "alice@test.local", "wrong"))
            .is_err()
    );
    let (mut ra, mut sa) = done(
        bw.login(&req(
            s,
            "personal",
            "alice@test.local",
            "correct horse alice",
        ))
        .unwrap(),
    );
    let (mut rb, mut sb) = done(
        bw.login(&req(s, "work", "bob@test.local", "correct horse bob"))
            .unwrap(),
    );
    assert!(ra.refresh.is_some() && ra.private_key.is_some());
    let ca = sa.sync(&mut ra).unwrap();
    let cb = sb.sync(&mut rb).unwrap();
    let ia = sa.items(&ca).unwrap();
    let ib = sb.items(&cb).unwrap();
    assert_eq!(ia.len(), 3);
    let forge = ia.iter().find(|i| i.name == "Forge").unwrap();
    assert_eq!(forge.password.as_ref().unwrap().expose(), "s3cret-a");
    assert_eq!(forge.uris[0], "app://org.gnome.Forge");
    let code = totp::code(
        &totp::parse(forge.totp.as_ref().unwrap().expose()).unwrap(),
        0,
    );
    assert_eq!(code.code.len(), 6);
    let key = ia.iter().find(|i| i.kind == ItemKind::SshKey).unwrap();
    assert_eq!(key.ssh_private.as_ref().unwrap().expose(), SSH_PRIVATE);
    assert!(
        ia.iter()
            .any(|i| i.kind == ItemKind::Note && i.notes.is_some())
    );
    assert_eq!(ib[0].username, "bob");
    assert!(!ca.contains("s3cret"), "the cache stays encrypted");

    // Offline unlock from the record; a fresh session syncs by refreshing.
    assert!(
        bw.unlock(&ra, Proof::Password(&Secret::text("nope".into())))
            .is_err()
    );
    let mut s2 = bw
        .unlock(
            &ra,
            Proof::Password(&Secret::text("correct horse alice".into())),
        )
        .unwrap();
    assert_eq!(s2.items(&ca).unwrap().len(), 3);
    assert!(s2.sync(&mut ra).is_ok(), "refresh token works");

    // PIN and the keyring's user key.
    ra.pin = Some(s2.wrap_pin(&ra, &Secret::text("2468".into())).unwrap());
    assert!(
        bw.unlock(&ra, Proof::Pin(&Secret::text("1111".into())))
            .is_err()
    );
    assert!(
        bw.unlock(&ra, Proof::Pin(&Secret::text("2468".into())))
            .is_ok()
    );
    let k = s2.user_key();
    assert!(bw.unlock(&ra, Proof::UserKey(&k)).is_ok());

    // 2FA (authenticator) on bob.
    let seed = wb.enable_totp().unwrap();
    match bw
        .login(&req(s, "work", "bob@test.local", "correct horse bob"))
        .unwrap()
    {
        LoginOutcome::SecondFactor(f) => assert!(f.contains(&Factor::Authenticator), "{f:?}"),
        _ => panic!("no 2FA asked"),
    }
    let mut r = req(s, "work", "bob@test.local", "correct horse bob");
    // The next step: the current one was spent enabling it (no reuse).
    let now = totp::code(&totp::parse(&seed).unwrap(), totp::now() + 30).code;
    r.factor = Some((Factor::Authenticator, now));
    let (_, _) = done(bw.login(&r).unwrap());
    let _ = keys::bw_kdf(&ra.kdf).unwrap();
}

/// The Passwords app's writes on a real Vaultwarden: a new
/// login and note, an edit (the old password into the history, a folder
/// set), delete to Deleted, restore, delete for good; folders listed.
#[test]
fn app_writes_edit_delete_restore_purge() {
    use crate::vault::write::{ItemChange, ItemWrite};
    let Some(vw) = Vaultwarden::start() else {
        eprintln!("SPECTRA_TEST_VAULTWARDEN not set: skipped");
        return;
    };
    let s = vw.url.as_str();
    testkit::register(s, "carol@test.local", "correct horse carol").unwrap();
    let folder = testkit::writer(s, "carol@test.local", "correct horse carol")
        .unwrap()
        .folder("Dev")
        .unwrap();
    let bw = Bitwarden;
    let (mut rec, mut ses) = done(
        bw.login(&req(
            s,
            "personal",
            "carol@test.local",
            "correct horse carol",
        ))
        .unwrap(),
    );
    let cache = ses.sync(&mut rec).unwrap();
    let groups = ses.groups(&cache);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "Dev");

    let new = ItemChange {
        kind: ItemKind::Login,
        name: Some("Router".into()),
        username: Some("admin".into()),
        password: Some(Secret::text("first-pw".into())),
        links: Some(vec![("https://router.test.local".into(), Some(1))]),
        ..Default::default()
    };
    let id = ses
        .write(&mut rec, &cache, &ItemWrite::Save(Box::new(new)))
        .unwrap();
    assert!(!id.is_empty());
    let note = ItemChange {
        kind: ItemKind::Note,
        name: Some("Recovery".into()),
        notes: Some(Secret::text("codes".into())),
        ..Default::default()
    };
    ses.write(&mut rec, &cache, &ItemWrite::Save(Box::new(note)))
        .unwrap();
    let cache = ses.sync(&mut rec).unwrap();
    let items = ses.items(&cache).unwrap();
    assert_eq!(items.len(), 2);
    let r = items.iter().find(|i| i.id == id).unwrap();
    assert_eq!(r.rules, vec![Some(1)]);

    let edit = ItemChange {
        id: Some(id.clone()),
        password: Some(Secret::text("second-pw".into())),
        folder: Some(folder.clone()),
        favorite: Some(true),
        ..Default::default()
    };
    ses.write(&mut rec, &cache, &ItemWrite::Save(Box::new(edit)))
        .unwrap();
    let cache = ses.sync(&mut rec).unwrap();
    let items = ses.items(&cache).unwrap();
    let r = items.iter().find(|i| i.id == id).unwrap();
    assert_eq!(r.password.as_ref().unwrap().expose(), "second-pw");
    assert_eq!(r.username, "admin", "untouched fields stay");
    assert_eq!(r.history.len(), 1);
    assert_eq!(r.history[0].1.expose(), "first-pw");
    assert_eq!(r.folder, folder);
    assert!(r.favorite && !r.password_changed.is_empty());

    // An edit from a stale cache is a conflict, not an overwrite.
    let stale = ItemChange {
        id: Some(id.clone()),
        name: Some("Stale".into()),
        ..Default::default()
    };
    let old_cache = cache.replace(&r.revised, "2020-01-01T00:00:00.000Z");
    let e = ses
        .write(&mut rec, &old_cache, &ItemWrite::Save(Box::new(stale)))
        .unwrap_err();
    assert!(format!("{e:#}").contains("changed elsewhere"), "{e:#}");

    ses.write(&mut rec, &cache, &ItemWrite::Delete(id.clone()))
        .unwrap();
    let cache = ses.sync(&mut rec).unwrap();
    let items = ses.items(&cache).unwrap();
    assert!(
        !items
            .iter()
            .find(|i| i.id == id)
            .unwrap()
            .deleted
            .is_empty()
    );
    ses.write(&mut rec, &cache, &ItemWrite::Restore(id.clone()))
        .unwrap();
    let cache = ses.sync(&mut rec).unwrap();
    let items = ses.items(&cache).unwrap();
    assert!(
        items
            .iter()
            .find(|i| i.id == id)
            .unwrap()
            .deleted
            .is_empty()
    );
    ses.write(&mut rec, &cache, &ItemWrite::Purge(id.clone()))
        .unwrap();
    let cache = ses.sync(&mut rec).unwrap();
    assert!(ses.items(&cache).unwrap().iter().all(|i| i.id != id));
}
