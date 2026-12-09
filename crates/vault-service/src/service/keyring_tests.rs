//! The keyring unlock at start (105, 111): a locked keyring is never asked
//! to unlock on a read; the service waits for the lock screen's unlock and
//! then opens the account by itself.

use std::sync::Arc;

use spectra_rt::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, NextLine};
use spectra_rt::net::UnixStream;
use spectra_secret::FakeStore;

use super::*;
use crate::accounts::MemStore;
use crate::output::clipboard::FakeClipboard;
use crate::vault::fake::FakeProvider;
use crate::vault::provider::AccountRecord;

const ITEMS: &str = r#"[{"id":"1","name":"Forge","username":"alice","password":"s3cret"}]"#;

struct NoType;
impl crate::output::typer::Typer for NoType {
    fn text(&self, _: &crate::secret::Secret) -> anyhow::Result<()> {
        Ok(())
    }
    fn key(&self, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
}
struct NoFocus;
impl crate::output::typer::FocusProbe for NoFocus {
    fn focused(&self) -> Option<String> {
        None
    }
}

async fn until(lines: &mut Lines<BufReader<UnixStream>>, want: &str) -> String {
    loop {
        let l = lines.next_line().await.unwrap().expect("open");
        if l.contains(want) {
            return l;
        }
    }
}

#[spectra_rt::test]
async fn opens_from_the_keyring_once_it_unlocks_without_a_prompt() {
    let t = tempfile::tempdir().unwrap();
    let sock = t.path().join("s-vault");
    let cfg = t.path().join("vault.toml");
    std::fs::write(&cfg, "[unlock]\nkeyring = true\n").unwrap();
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
    let keyring = Arc::new(FakeStore::locked());
    keyring
        .items
        .lock()
        .unwrap()
        .insert(core::keyring_key("personal"), "key:a@x".into());
    let provider = FakeProvider::default().with_user("a@x", "pw-a", ITEMS);
    let (s2, k2) = (sock.clone(), keyring.clone());
    let (done_tx, done) = spectra_rt::sync::oneshot::channel();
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
                keyring: k2,
                sheets_app: Arc::new(super::sheets::NoSheetsApp),
                reader: Arc::new(crate::fingerprint::NoReader),
            },
            source: Box::new(move || src.clone()),
            shutdown: Box::pin(std::future::pending()),
            session: false,
        };
        let _ = done_tx.send(spectra_rt::block_on(serve(o)).is_ok());
    });
    let mut s = None;
    for _ in 0..100 {
        if let Ok(c) = UnixStream::connect(&sock).await {
            s = Some(c);
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    let s = s.expect("the service listens");
    let mut lines = BufReader::new(s.clone()).lines();
    let mut w = s;
    w.write_all(b"{\"type\":\"hello\",\"client\":\"shell\"}\n")
        .await
        .unwrap();
    until(&mut lines, "\"status\":\"locked\"").await;
    spectra_rt::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(keyring.prompts(), 0, "a read never prompts");

    keyring.unlock_now();
    until(&mut lines, "\"status\":\"unlocked\"").await;
    assert_eq!(keyring.prompts(), 0);

    w.write_all(b"{\"type\":\"quit\"}\n").await.unwrap();
    until(&mut lines, "\"type\":\"bye\"").await;
    assert!(done.await.unwrap());
}
