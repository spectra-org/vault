//! The unlock sheet (VK1) with the fake provider: the shell
//! asks `unlock_ask`, the sheets client gets the sheet, a wrong password
//! brings it back with the error, the right one unlocks; cancel fails.

use std::sync::Arc;

use spectra_rt::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, NextLine};
use spectra_rt::net::UnixStream;

use super::*;
use crate::accounts::MemStore;
use crate::output::clipboard::FakeClipboard;
use crate::output::typer::{FocusProbe, Typer};
use crate::secret::Secret;
use crate::vault::fake::FakeProvider;
use crate::vault::provider::AccountRecord;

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

const ITEMS: &str = r#"[{"id":"1","name":"Forge","username":"alice","password":"s3cret"}]"#;

type Rd = Lines<BufReader<UnixStream>>;

async fn until(lines: &mut Rd, want: &str) -> String {
    loop {
        let l = lines.next_line().await.unwrap().expect("open");
        if l.contains(want) {
            return l;
        }
    }
}

async fn send(w: &mut UnixStream, s: &str) {
    w.write_all(format!("{s}\n").as_bytes()).await.unwrap();
}

async fn connect(sock: &std::path::Path) -> (Rd, UnixStream) {
    for _ in 0..100 {
        if let Ok(c) = UnixStream::connect(sock).await {
            return (BufReader::new(c.clone()).lines(), c);
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the service listens");
}

/// The service on a temp socket with account "personal" (locked,
/// password `pw-a`) and `app` as its sheets app.
fn service(app: Arc<dyn sheets::SheetsApp>) -> (tempfile::TempDir, std::path::PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let sock = t.path().join("s-vault");
    let cfg = t.path().join("vault.toml");
    std::fs::write(&cfg, "").unwrap();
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
                sheets_app: app,
                reader: Arc::new(crate::fingerprint::NoReader),
            },
            source: Box::new(move || src.clone()),
            shutdown: Box::pin(std::future::pending()),
            session: false,
        };
        let _ = spectra_rt::block_on(serve(o));
    });
    (t, sock)
}

/// Connects as `client` and waits for its first state.
async fn hello(sock: &std::path::Path, client: &str) -> (Rd, UnixStream) {
    let (mut l, mut w) = connect(sock).await;
    send(
        &mut w,
        &format!(r#"{{"type":"hello","client":"{client}"}}"#),
    )
    .await;
    until(&mut l, "\"type\":\"state\"").await;
    (l, w)
}

fn id_of(sheet: &str) -> u64 {
    serde_json::from_str::<serde_json::Value>(sheet).unwrap()["id"]
        .as_u64()
        .unwrap()
}

/// Counts its starts; the test connects the "app" itself.
#[derive(Default)]
struct Starts(std::sync::atomic::AtomicUsize);

impl sheets::SheetsApp for Starts {
    fn start(&self) -> anyhow::Result<()> {
        self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
}

impl Starts {
    async fn at_least(&self, n: usize, ms: u64) -> bool {
        for _ in 0..ms / 20 {
            if self.0.load(std::sync::atomic::Ordering::Relaxed) >= n {
                return true;
            }
            spectra_rt::time::sleep(Duration::from_millis(20)).await;
        }
        false
    }
}

#[spectra_rt::test]
async fn a_sheet_the_quitting_app_took_along_comes_back_in_the_next() {
    // The sheets app quits right after a typed secret; a sheet that
    // reached it as it quit (the bubble for the field still focused after
    // an unlock) is shown by the app started next.
    let starts = Arc::new(Starts::default());
    let (_t, sock) = service(starts.clone());
    let (mut sl, sw) = hello(&sock, "sheets").await;
    let (_l, mut w) = hello(&sock, "shell").await;
    spectra_rt::time::sleep(Duration::from_millis(100)).await;
    send(&mut w, r#"{"type":"unlock_ask"}"#).await;
    let id = id_of(&until(&mut sl, "\"type\":\"sheet\"").await);
    drop((sl, sw));
    assert!(starts.at_least(1, 2000).await, "started again");
    let (mut sl, _sw) = hello(&sock, "sheets").await;
    let s = until(&mut sl, "\"type\":\"sheet\"").await;
    assert_eq!(id_of(&s), id, "the same sheet");
}

#[spectra_rt::test]
async fn the_app_is_started_again_until_one_connects() {
    // A start while the old app still quits is a no-op (one start at a
    // time): asked again until a client comes.
    let starts = Arc::new(Starts::default());
    let (_t, sock) = service(starts.clone());
    let (_l, mut w) = hello(&sock, "shell").await;
    send(&mut w, r#"{"type":"unlock_ask"}"#).await;
    assert!(starts.at_least(2, 2000).await, "asked again");
    let (mut sl, _sw) = hello(&sock, "sheets").await;
    until(&mut sl, "\"type\":\"sheet\"").await;
}

#[spectra_rt::test]
async fn unlock_sheet_retries_then_unlocks_and_cancel_fails() {
    let (_t, sock) = service(Arc::new(sheets::NoSheetsApp));
    let (mut sl, mut sw) = connect(&sock).await;
    send(&mut sw, r#"{"type":"hello","client":"sheets"}"#).await;
    until(&mut sl, "\"type\":\"state\"").await;
    let (mut l, mut w) = connect(&sock).await;
    send(&mut w, r#"{"type":"hello","client":"shell"}"#).await;
    until(&mut l, "\"type\":\"state\"").await;
    // Give the sheets client's hello time to subscribe.
    spectra_rt::time::sleep(Duration::from_millis(100)).await;

    send(
        &mut w,
        r#"{"type":"unlock_ask","reason":"Spectra launcher"}"#,
    )
    .await;
    let s = until(&mut sl, "\"type\":\"sheet\"").await;
    assert!(
        s.contains("\"kind\":\"unlock\"") && s.contains("\"account\":\"personal\""),
        "{s}"
    );
    let id = serde_json::from_str::<serde_json::Value>(&s).unwrap()["id"]
        .as_u64()
        .unwrap();
    send(
        &mut sw,
        &format!(r#"{{"type":"sheet_answer","id":{id},"ok":true,"secret":"nope"}}"#),
    )
    .await;
    let s = until(&mut sl, "\"type\":\"sheet\"").await;
    assert!(s.contains("wrong master password"), "{s}");
    send(
        &mut sw,
        &format!(r#"{{"type":"sheet_answer","id":{id},"ok":true,"secret":"pw-a"}}"#),
    )
    .await;
    let d = until(&mut l, "\"op\":\"unlock\"").await;
    assert!(d.contains("\"type\":\"done\""), "{d}");
    until(&mut sl, "sheet_gone").await;
    assert!(!d.contains("pw-a"));

    send(&mut w, r#"{"type":"lock"}"#).await;
    until(&mut l, "\"status\":\"locked\"").await;
    send(&mut w, r#"{"type":"unlock_ask"}"#).await;
    let s = until(&mut sl, "\"type\":\"sheet\"").await;
    let id = serde_json::from_str::<serde_json::Value>(&s).unwrap()["id"]
        .as_u64()
        .unwrap();
    send(
        &mut sw,
        &format!(r#"{{"type":"sheet_answer","id":{id},"ok":false}}"#),
    )
    .await;
    let d = until(&mut l, "\"op\":\"unlock\"").await;
    assert!(d.contains("cancelled"), "{d}");
}
