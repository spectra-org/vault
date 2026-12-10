//! The service on a temp socket with the fake provider (105): unlock,
//! search, copy (and its clear), privacy while sharing, the screen lock,
//! typing off, the SSH agent asking the shell, quit.

use std::sync::{Arc, Mutex};

use spectra_rt::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines, NextLine};
use spectra_rt::net::UnixStream;

use super::*;
use crate::accounts::MemStore;
use crate::output::clipboard::FakeClipboard;
use crate::output::typer::{FocusProbe, Typer};
use crate::secret::Secret;
use crate::ssh::wire::{self, Reader, Writer};
use crate::vault::fake::FakeProvider;
use crate::vault::provider::AccountRecord;

struct NoType(Mutex<Vec<String>>);
impl Typer for NoType {
    fn text(&self, s: &Secret) -> anyhow::Result<()> {
        self.0.lock().unwrap().push(s.expose().into());
        Ok(())
    }
    fn key(&self, _: &str) -> anyhow::Result<()> {
        Ok(())
    }
}
struct Focus;
impl FocusProbe for Focus {
    fn focused(&self) -> Option<String> {
        Some("0x1".into())
    }
}

const ITEMS: &str = r#"[
  {"id":"1","name":"Forge","username":"alice","password":"s3cret","totp":"JBSWY3DPEHPK3PXP","uris":["app://org.gnome.Forge","https://forge.test.local"]},
  {"id":"2","name":"git key","kind":"ssh_key","ssh_private":"KEY","ssh_public":"ssh-ed25519 AAAA test"}
]"#;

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

#[spectra_rt::test]
async fn unlock_search_copy_privacy_lock_ssh_quit() {
    let t = tempfile::tempdir().unwrap();
    let sock = t.path().join("s-vault");
    let ssh_sock = t.path().join("s-vault-ssh");
    let cfg = t.path().join("vault.toml");
    std::fs::write(
        &cfg,
        "[clipboard]\nclear_s = 1\n[ssh]\nenable = true\nask = \"shell\"\n",
    )
    .unwrap();
    let src = Source::App(cfg);
    let ed = include_str!("../bitwarden/testdata/ed25519");
    let items = ITEMS.replace("\"KEY\"", &serde_json::to_string(ed).unwrap());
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
        .insert("personal".into(), items.clone());
    let provider = FakeProvider::default().with_user("a@x", "pw-a", &items);
    let clip = Arc::new(FakeClipboard::default());
    let (done_tx, done) = spectra_rt::sync::oneshot::channel();
    let (s2, ssh2, clip2) = (sock.clone(), ssh_sock.clone(), clip.clone());
    std::thread::spawn(move || {
        let o = Opts {
            socket: s2,
            ssh_socket: Some(ssh2),
            store,
            deps: Deps {
                provider: Arc::new(provider),
                clipboard: clip2,
                typer: Arc::new(NoType(Mutex::default())),
                focus: Arc::new(Focus),
                keyring: Arc::new(spectra_secret::FakeStore::default()),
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
    assert!(until(&mut lines, "hello").await.contains("\"version\":1"));
    let st = until(&mut lines, "\"type\":\"state\"").await;
    assert!(
        st.contains("\"status\":\"locked\"") && st.contains("\"ssh\":true"),
        "{st}"
    );
    send(&mut w, r#"{"type":"hello","client":"shell"}"#).await;

    send(
        &mut w,
        r#"{"type":"unlock","account":"personal","secret":"nope"}"#,
    )
    .await;
    assert!(
        until(&mut lines, "failed")
            .await
            .contains("wrong master password")
    );
    send(
        &mut w,
        r#"{"type":"unlock","account":"personal","secret":"pw-a"}"#,
    )
    .await;
    until(&mut lines, r#""op":"unlock""#).await;
    until(&mut lines, "\"status\":\"unlocked\"").await;

    send(
        &mut w,
        r#"{"type":"search","query":"","app":"org.gnome.Forge"}"#,
    )
    .await;
    let items_line = until(&mut lines, "\"type\":\"items\"").await;
    assert!(
        items_line.contains("\"id\":\"personal:1\"") && items_line.contains("\"matched\":true"),
        "{items_line}"
    );
    assert!(
        items_line.contains("\"codes\":[[\"personal:1\""),
        "{items_line}"
    );
    assert!(!items_line.contains("s3cret"), "no secret in rows");

    send(
        &mut w,
        r#"{"type":"copy","id":"personal:1","field":"password"}"#,
    )
    .await;
    assert!(
        until(&mut lines, r#""op":"copy""#)
            .await
            .contains("clears in 1 s")
    );
    assert_eq!(clip.text.lock().unwrap().as_deref(), Some("s3cret"));
    spectra_rt::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(*clip.text.lock().unwrap(), None, "cleared");

    send(
        &mut w,
        r#"{"type":"type","id":"personal:1","field":"password","window":"0x1"}"#,
    )
    .await;
    assert!(
        until(&mut lines, r#""op":"type""#)
            .await
            .contains("typing is off")
    );

    send(&mut w, r#"{"type":"sharing","on":true}"#).await;
    until(&mut lines, "\"private\":true").await;
    send(
        &mut w,
        r#"{"type":"reveal","id":"personal:1","field":"password"}"#,
    )
    .await;
    assert!(
        until(&mut lines, r#""op":"reveal""#)
            .await
            .contains("not allowed"),
        "the shell may not reveal (only the apps and the CLI)"
    );
    send(&mut w, r#"{"type":"search","query":"for"}"#).await;
    let l = until(&mut lines, "\"type\":\"items\"").await;
    assert!(
        l.contains("\"subtitle\":\"\"") && l.contains("\"codes\":[]"),
        "{l}"
    );
    send(&mut w, r#"{"type":"sharing","on":false}"#).await;
    until(&mut lines, "\"private\":false").await;

    // The SSH agent: list, then a signature the shell allows.
    let mut a = UnixStream::connect(&ssh_sock).await.unwrap();
    a.write_all(&Writer::default().u8(wire::REQUEST_IDENTITIES).frame())
        .await
        .unwrap();
    let reply = read_frame(&mut a).await;
    let mut r = Reader(&reply);
    assert_eq!(r.u8(), Some(wire::IDENTITIES_ANSWER));
    assert_eq!(r.u32(), Some(1));
    let blob = r.string().unwrap().to_vec();
    let mut req = Writer::default();
    req.u8(wire::SIGN_REQUEST)
        .string(&blob)
        .string(b"data")
        .u32(0);
    a.write_all(&req.frame()).await.unwrap();
    let ask = until(&mut lines, "ssh_ask").await;
    assert!(ask.contains("\"key\":\"git key\""), "{ask}");
    let id: u64 = serde_json::from_str::<serde_json::Value>(&ask).unwrap()["id"]
        .as_u64()
        .unwrap();
    send(
        &mut w,
        &format!(r#"{{"type":"ssh_answer","id":{id},"allow":true}}"#),
    )
    .await;
    assert_eq!(read_frame(&mut a).await[0], wire::SIGN_RESPONSE);

    send(&mut w, r#"{"type":"screen_locked"}"#).await;
    until(&mut lines, "\"status\":\"locked\"").await;
    send(
        &mut w,
        r#"{"type":"copy","id":"personal:1","field":"password"}"#,
    )
    .await;
    assert!(until(&mut lines, r#""op":"copy""#).await.contains("failed"));

    // VS1 routed over the socket; a class not listed is refused before
    // any window is looked at (no Hyprland here).
    send(
        &mut w,
        r#"{"type":"fill_request","class":"kitty","url":"https://forge.test.local"}"#,
    )
    .await;
    let l = until(&mut lines, r#""op":"fill_request""#).await;
    assert!(l.contains("failed") && l.contains("request_classes"), "{l}");

    send(&mut w, r#"{"type":"quit"}"#).await;
    until(&mut lines, "\"type\":\"bye\"").await;
    assert!(done.await.unwrap());
    assert!(!sock.exists() && !ssh_sock.exists());
}

async fn read_frame(a: &mut UnixStream) -> Vec<u8> {
    let mut len = [0u8; 4];
    a.read_exact(&mut len).await.unwrap();
    let mut m = vec![0u8; u32::from_be_bytes(len) as usize];
    a.read_exact(&mut m).await.unwrap();
    m
}
