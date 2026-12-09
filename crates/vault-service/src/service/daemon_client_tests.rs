//! The Spectra daemon as a client: it keeps the service
//! running and learns nothing of the vault: `hello` and `bye` only, never
//! the state (account names, statuses). Other clients still get the state,
//! after their `hello` or a short silence.

use std::sync::{Arc, Mutex};

use spectra_rt::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, NextLine};
use spectra_rt::net::UnixStream;

use super::*;
use crate::accounts::MemStore;
use crate::output::clipboard::FakeClipboard;
use crate::output::typer::{FocusProbe, Typer};
use crate::secret::Secret;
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
        None
    }
}

type Rd = Lines<BufReader<UnixStream>>;

async fn next(lines: &mut Rd, within: Duration) -> Option<String> {
    spectra_rt::time::timeout(within, lines.next_line())
        .await
        .ok()
        .and_then(|l| l.ok().flatten())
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

#[spectra_rt::test]
async fn the_daemon_gets_hello_and_bye_only() {
    let t = tempfile::tempdir().unwrap();
    let sock = t.path().join("s-vault");
    let src = Source::App(t.path().join("vault.toml"));
    let store = Arc::new(MemStore::default());
    store.put(AccountRecord {
        name: "personal".into(),
        server: "http://127.0.0.1:1".into(),
        email: "a@x".into(),
        user_key: "pw:pw-a".into(),
        ..Default::default()
    });
    let s2 = sock.clone();
    std::thread::spawn(move || {
        let o = Opts {
            socket: s2,
            ssh_socket: None,
            store,
            deps: Deps {
                provider: Arc::new(FakeProvider::default()),
                clipboard: Arc::new(FakeClipboard::default()),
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
        let _ = spectra_rt::block_on(serve(o));
    });

    let (mut daemon, mut dw) = connect(&sock).await;
    dw.write_all(b"{\"type\":\"hello\",\"client\":\"spectra\"}\n")
        .await
        .unwrap();
    let hello = next(&mut daemon, Duration::from_secs(5)).await.unwrap();
    assert!(hello.contains("\"type\":\"hello\""), "{hello}");
    assert_eq!(
        next(&mut daemon, Duration::from_millis(300)).await,
        None,
        "no state for the daemon"
    );

    // A client that says nothing still gets the state (after GREET).
    let (mut quiet, mut qw) = connect(&sock).await;
    assert!(
        next(&mut quiet, Duration::from_secs(5))
            .await
            .unwrap()
            .contains("hello")
    );
    let st = next(&mut quiet, Duration::from_secs(5)).await.unwrap();
    assert!(
        st.contains("\"type\":\"state\"") && st.contains("personal"),
        "{st}"
    );
    // The shell, saying hello at once, gets it right after.
    let (mut shell, mut sw) = connect(&sock).await;
    sw.write_all(b"{\"type\":\"hello\",\"client\":\"shell\"}\n")
        .await
        .unwrap();
    assert!(
        next(&mut shell, Duration::from_secs(5))
            .await
            .unwrap()
            .contains("hello")
    );
    assert!(
        next(&mut shell, Duration::from_secs(5))
            .await
            .unwrap()
            .contains("\"type\":\"state\"")
    );

    // Quit: the daemon hears `bye` (and holds its restarts), nothing before it.
    qw.write_all(b"{\"type\":\"quit\"}\n").await.unwrap();
    let bye = next(&mut daemon, Duration::from_secs(5)).await.unwrap();
    assert_eq!(bye, r#"{"type":"bye"}"#);
}
