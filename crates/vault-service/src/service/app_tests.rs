//! The Passwords app's requests on a temp socket with the
//! fake provider: the list with Deleted, folders, security warnings; a
//! detail; reveal and history only for trusted clients and never while
//! sharing; save (edit + new, history kept), delete, restore, purge; the
//! generator; accounts_open waiting for the app.

use std::sync::Arc;

use spectra_rt::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, NextLine};
use spectra_rt::net::UnixStream;

use super::*;
use crate::accounts::MemStore;
use crate::output::clipboard::FakeClipboard;
use crate::vault::fake::FakeProvider;
use crate::vault::provider::AccountRecord;

const ITEMS: &str = r#"[
  {"id":"1","name":"GitHub","username":"alice","password":"hunter2","totp":"JBSWY3DPEHPK3PXP","uris":["https://github.com"],"notes":"recovery","history":[{"date":"2026-10-12T00:00:00.000Z","password":"older"}]},
  {"id":"2","name":"Router","username":"admin","password":"hunter2","folder":"f1"},
  {"id":"3","name":"Old","username":"x","password":"c7#Qm-vT2pX!r9Lw","deleted":"2026-11-01T00:00:00.000Z"}
]"#;

type Rd = Lines<BufReader<UnixStream>>;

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

async fn connect(sock: &std::path::Path, client: &str) -> (Rd, UnixStream) {
    let s = UnixStream::connect(sock).await.unwrap();
    let mut lines = BufReader::new(s.clone()).lines();
    let mut w = s;
    send(
        &mut w,
        &format!(r#"{{"type":"hello","client":"{client}"}}"#),
    )
    .await;
    until(&mut lines, "\"type\":\"state\"").await;
    (lines, w)
}

#[spectra_rt::test]
async fn library_edit_delete_restore_generate() {
    let t = tempfile::tempdir().unwrap();
    let sock = t.path().join("s-vault");
    let cfg = t.path().join("vault.toml");
    std::fs::write(&cfg, "[window]\nclose = \"quit\"\n").unwrap();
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
                sheets_app: Arc::new(super::sheets::NoSheetsApp),
                reader: Arc::new(crate::fingerprint::NoReader),
            },
            source: Box::new(move || src.clone()),
            shutdown: Box::pin(std::future::pending()),
            session: false,
        };
        let _ = spectra_rt::block_on(serve(o));
    });
    for _ in 0..100 {
        if sock.exists() {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }

    // accounts_open with no app: kept for the next app.
    let (mut cli, mut cw) = connect(&sock, "cli").await;
    send(&mut cw, r#"{"type":"accounts_open"}"#).await;
    until(&mut cli, r#""op":"accounts_open""#).await;

    let (mut l, mut w) = connect(&sock, "app").await;
    until(&mut l, "\"type\":\"accounts_open\"").await;
    send(
        &mut w,
        r#"{"type":"unlock","account":"personal","secret":"pw-a"}"#,
    )
    .await;
    let st = until(&mut l, "\"status\":\"unlocked\"").await;
    assert!(st.contains(r#""close":"quit""#), "{st}");

    send(&mut w, r#"{"type":"library"}"#).await;
    let lib = until(&mut l, "\"type\":\"library\"").await;
    let v: serde_json::Value = serde_json::from_str(&lib).unwrap();
    let items = v["items"].as_array().unwrap();
    assert_eq!(items.len(), 3, "Deleted too: {lib}");
    let by = |id: &str| items.iter().find(|i| i["id"] == id).unwrap().clone();
    assert_eq!(by("personal:1")["weak"], true);
    assert_eq!(by("personal:1")["reused"], true);
    assert_eq!(by("personal:2")["folder"], "personal:f1");
    assert_eq!(by("personal:3")["deleted"], true);
    assert_eq!(by("personal:3")["reused"], false);
    assert!(!lib.contains("hunter2"), "no secret in the list");

    // Search (and so autofill) leaves Deleted out.
    send(&mut w, r#"{"type":"search","query":"old"}"#).await;
    let s = until(&mut l, "\"type\":\"items\"").await;
    assert!(!s.contains("personal:3"), "{s}");

    send(&mut w, r#"{"type":"show","id":"personal:1"}"#).await;
    let d = until(&mut l, "\"type\":\"detail\"").await;
    assert!(
        d.contains(r#""history":1"#)
            && d.contains("https://github.com")
            && d.contains(r#""editable":true"#),
        "{d}"
    );
    send(&mut w, r#"{"type":"history","id":"personal:1"}"#).await;
    assert!(
        until(&mut l, "\"type\":\"history\"")
            .await
            .contains("older")
    );

    // An edit: the old password goes into the history.
    send(
        &mut w,
        r#"{"type":"item_save","req":"a1","item":{"id":"personal:1","password":"fjord-Ample-tulip-73","favorite":true}}"#,
    )
    .await;
    let r = until(&mut l, r#""req":"a1""#).await;
    assert!(
        r.contains(r#""ok":true"#) && r.contains("personal:1"),
        "{r}"
    );
    {
        let srv = server.lock().unwrap();
        let items = &srv.users["a@x"].1;
        assert!(
            items.contains("fjord-Ample-tulip-73") && items.contains(r#""password":"hunter2""#)
        );
    }
    send(&mut w, r#"{"type":"library"}"#).await;
    let lib = until(&mut l, "\"type\":\"library\"").await;
    assert!(
        lib.contains(r#""favorite":true"#),
        "synced after the write: {lib}"
    );

    // A new login, then delete, restore, purge.
    send(
        &mut w,
        r#"{"type":"item_save","req":"a2","item":{"account":"personal","kind":"login","name":"Router 2","username":"root","password":"x"}}"#,
    )
    .await;
    let r = until(&mut l, r#""req":"a2""#).await;
    let id = serde_json::from_str::<serde_json::Value>(&r).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(id.starts_with("personal:new"), "{r}");
    send(
        &mut w,
        &format!(r#"{{"type":"item_delete","req":"a3","id":"{id}"}}"#),
    )
    .await;
    assert!(
        until(&mut l, r#""req":"a3""#)
            .await
            .contains(r#""ok":true"#)
    );
    send(
        &mut w,
        &format!(r#"{{"type":"item_restore","req":"a4","id":"{id}"}}"#),
    )
    .await;
    assert!(
        until(&mut l, r#""req":"a4""#)
            .await
            .contains(r#""ok":true"#)
    );
    send(
        &mut w,
        &format!(r#"{{"type":"item_delete","req":"a5","id":"{id}","purge":true}}"#),
    )
    .await;
    assert!(
        until(&mut l, r#""req":"a5""#)
            .await
            .contains(r#""ok":true"#)
    );
    assert!(!server.lock().unwrap().users["a@x"].1.contains("Router 2"));
    send(
        &mut w,
        r#"{"type":"item_save","req":"a6","item":{"account":"personal","kind":"card","name":"x"}}"#,
    )
    .await;
    assert!(
        until(&mut l, r#""req":"a6""#)
            .await
            .contains(r#""ok":false"#)
    );

    send(
        &mut w,
        r#"{"type":"generate","req":"g1","options":{"kind":"characters","length":24}}"#,
    )
    .await;
    let g = until(&mut l, "\"type\":\"generated\"").await;
    let v: serde_json::Value = serde_json::from_str(&g).unwrap();
    assert_eq!(v["value"].as_str().unwrap().chars().count(), 24);

    // The shell may not: reveal, history, writes, the generator.
    let (mut sl, mut sw) = connect(&sock, "shell").await;
    send(&mut sw, r#"{"type":"history","id":"personal:1"}"#).await;
    assert!(until(&mut sl, "not allowed").await.contains("history"));
    send(
        &mut sw,
        r#"{"type":"item_delete","req":"s1","id":"personal:1"}"#,
    )
    .await;
    until(&mut sl, "not allowed").await;

    // Sharing: no history, no writes.
    send(&mut w, r#"{"type":"sharing","on":true}"#).await;
    until(&mut l, "\"private\":true").await;
    send(&mut w, r#"{"type":"history","id":"personal:1"}"#).await;
    assert!(until(&mut l, r#""op":"history""#).await.contains("shared"));
    send(
        &mut w,
        r#"{"type":"item_delete","req":"a7","id":"personal:1"}"#,
    )
    .await;
    assert!(until(&mut l, r#""req":"a7""#).await.contains("shared"));
    send(&mut w, r#"{"type":"quit"}"#).await;
}
