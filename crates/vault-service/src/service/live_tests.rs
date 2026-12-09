//! The service against a throwaway Vaultwarden on 127.0.0.1 (105): login,
//! PIN set, lock, unlock with the PIN, a restarted service unlocking with
//! the PIN from disk. Runs when `SPECTRA_TEST_VAULTWARDEN` is set
//! (tools/vault-test/run.sh), else passes without doing anything.

use std::sync::Arc;

use spectra_rt::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, NextLine};
use spectra_rt::net::UnixStream;

use super::*;
use crate::accounts::JsonStore;
use crate::bitwarden::testkit::{self, Vaultwarden};
use crate::output::clipboard::FakeClipboard;
use crate::output::typer::{FocusProbe, Typer};
use crate::secret::Secret;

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

type Rd = Lines<BufReader<UnixStream>>;

pub(super) struct Running {
    pub lines: Rd,
    pub w: UnixStream,
    done: spectra_rt::sync::oneshot::Receiver<bool>,
}

impl Running {
    pub async fn until(&mut self, want: &str) -> String {
        loop {
            let l = self.lines.next_line().await.unwrap().expect("open");
            if l.contains(want) {
                return l;
            }
        }
    }
    pub async fn send(&mut self, s: &str) {
        self.w.write_all(format!("{s}\n").as_bytes()).await.unwrap();
    }
    /// Sends `s` and waits for this op's `done` or `failed`.
    pub async fn ask(&mut self, s: &str, op: &str) -> String {
        self.send(s).await;
        loop {
            let l = self.until(&format!("\"op\":\"{op}\"")).await;
            if l.contains("\"type\":\"done\"") || l.contains("\"type\":\"failed\"") {
                return l;
            }
        }
    }
    pub async fn quit(mut self) {
        self.send(r#"{"type":"quit"}"#).await;
        self.until("\"type\":\"bye\"").await;
        assert!(self.done.await.unwrap());
    }
}

/// A service with the real Bitwarden adapter and a JSON store in `state`.
pub(super) async fn start(dir: &std::path::Path, state: &std::path::Path) -> Running {
    let sock = dir.join("s-vault");
    let cfg = dir.join("vault.toml");
    if !cfg.exists() {
        std::fs::write(&cfg, "").unwrap();
    }
    let src = Source::App(cfg);
    let store = Arc::new(JsonStore::new(state.to_path_buf()));
    let (done_tx, done) = spectra_rt::sync::oneshot::channel();
    let s2 = sock.clone();
    std::thread::spawn(move || {
        let o = Opts {
            socket: s2,
            ssh_socket: None,
            store,
            deps: Deps {
                provider: Arc::new(crate::bitwarden::Bitwarden),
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
        let _ = done_tx.send(spectra_rt::block_on(serve(o)).is_ok());
    });
    let mut s = None;
    for _ in 0..200 {
        if let Ok(c) = UnixStream::connect(&sock).await {
            s = Some(c);
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    let s = s.expect("the service listens");
    let mut r = Running {
        lines: BufReader::new(s.clone()).lines(),
        w: s,
        done,
    };
    // As the CLI: logins and PINs come only from it or the sheets app (106).
    r.send(r#"{"type":"hello","client":"cli"}"#).await;
    r.until("\"type\":\"state\"").await;
    r
}

#[spectra_rt::test]
async fn login_pin_lock_unlock_with_pin_and_after_restart() {
    let Some(vw) = Vaultwarden::start() else {
        eprintln!("SPECTRA_TEST_VAULTWARDEN not set: skipped");
        return;
    };
    let s = vw.url.clone();
    testkit::register(&s, "Carol@Test.local", "correct horse carol").unwrap();
    pin_round(&s).await;
}

/// The same with Argon2id (bitwarden.com's default for new accounts).
#[spectra_rt::test]
async fn login_pin_argon2id() {
    let Some(vw) = Vaultwarden::start() else {
        eprintln!("SPECTRA_TEST_VAULTWARDEN not set: skipped");
        return;
    };
    let s = vw.url.clone();
    let kdf = crate::vault::provider::Kdf {
        kind: 1,
        iterations: 3,
        memory: Some(64),
        parallelism: Some(4),
    };
    testkit::register_with(&s, "Carol@Test.local", "correct horse carol", &kdf).unwrap();
    pin_round(&s).await;
}

async fn pin_round(s: &str) {
    let t = tempfile::tempdir().unwrap();
    let state = t.path().join("state");
    let mut r = start(t.path(), &state).await;
    let l = r
        .ask(
            &format!(
                r#"{{"type":"login","name":"personal","server":"{s}","email":"Carol@Test.local","password":"correct horse carol"}}"#
            ),
            "login",
        )
        .await;
    assert!(l.contains("\"type\":\"done\""), "{l}");
    let l = r
        .ask(r#"{"type":"pin","account":"personal","pin":"2468"}"#, "pin")
        .await;
    assert!(l.contains("\"type\":\"done\""), "{l}");
    let l = r.ask(r#"{"type":"lock"}"#, "lock").await;
    assert!(l.contains("\"type\":\"done\""), "{l}");
    let l = r
        .ask(
            r#"{"type":"unlock","account":"personal","secret":"1111","method":"pin"}"#,
            "unlock",
        )
        .await;
    assert!(l.contains("wrong PIN"), "{l}");
    let l = r
        .ask(
            r#"{"type":"unlock","account":"personal","secret":"2468","method":"pin"}"#,
            "unlock",
        )
        .await;
    assert!(l.contains("\"type\":\"done\""), "{l}");
    r.quit().await;

    // A new service reads the PIN from disk.
    let mut r = start(t.path(), &state).await;
    let l = r
        .ask(
            r#"{"type":"unlock","account":"personal","secret":"2468","method":"pin"}"#,
            "unlock",
        )
        .await;
    assert!(l.contains("\"type\":\"done\""), "{l}");
    r.quit().await;
}

/// The launcher lag report: a search round trip through the
/// real service over 400 Bitwarden items (item keys, TOTP on some), with
/// and without a focused app. Prints the times; fails above a frame.
#[spectra_rt::test]
async fn search_round_trip_is_under_a_frame() {
    let Some(vw) = Vaultwarden::start() else {
        eprintln!("SPECTRA_TEST_VAULTWARDEN not set: skipped");
        return;
    };
    let s = vw.url.clone();
    testkit::register(&s, "erin@test.local", "correct horse erin").unwrap();
    let w = testkit::writer(&s, "erin@test.local", "correct horse erin").unwrap();
    for i in 0..400 {
        let totp = if i % 4 == 0 { "JBSWY3DPEHPK3PXP" } else { "" };
        w.login(
            &format!("Site {i}"),
            &format!("user{i}"),
            "pw",
            totp,
            &[
                &format!("https://login.site{i}.example.org/x"),
                "app://firefox",
            ],
            i % 2 == 0,
        )
        .unwrap();
    }
    let t = tempfile::tempdir().unwrap();
    let mut r = start(t.path(), &t.path().join("state")).await;
    let l = r
        .ask(
            &format!(
                r#"{{"type":"login","name":"personal","server":"{s}","email":"erin@test.local","password":"correct horse erin"}}"#
            ),
            "login",
        )
        .await;
    assert!(l.contains("\"type\":\"done\""), "{l}");
    for app in ["", "firefox", "zen"] {
        let t0 = std::time::Instant::now();
        let n = 20;
        for q in 0..n {
            let query = ["", "s", "si", "sit", "site"][q % 5];
            r.send(&format!(
                r#"{{"type":"search","query":"{query}","app":"{app}","limit":50}}"#
            ))
            .await;
            r.until("\"type\":\"items\"").await;
        }
        let per = t0.elapsed() / n as u32;
        eprintln!("search round trip, app {app:?}: {per:?}");
        assert!(per < Duration::from_millis(16), "{per:?}");
    }
    r.quit().await;
}
