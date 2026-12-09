//! The accounts page over the socket (106) with the fake provider: a
//! declared account shows locked and "Sign in needed"; the shell may not
//! send the master password or a code; the CLI (or the sheets app) adds an
//! account through the steps (authenticator code wrong, then right), signs
//! the declared one in (the password asked as a step), signs out, removes;
//! Test connection.

use std::collections::VecDeque;
use std::sync::Arc;

use serde_json::Value;
use spectra_rt::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, NextLine};
use spectra_rt::net::UnixStream;

use super::*;
use crate::accounts::{AccountStore, MemStore};
use crate::output::clipboard::FakeClipboard;
use crate::output::typer::{FocusProbe, Typer};
use crate::secret::Secret;
use crate::vault::fake::FakeProvider;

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

struct Client {
    l: Rd,
    w: UnixStream,
    first: Value,
    /// Lines `ask` read past while waiting for its `vault_done`: a state can
    /// come before it (the sign-in step), and a later `until` looks for it.
    back: VecDeque<Value>,
}

impl Client {
    async fn new(sock: &std::path::Path, who: &str) -> Self {
        for _ in 0..100 {
            if let Ok(c) = UnixStream::connect(sock).await {
                let mut me = Self {
                    l: BufReader::new(c.clone()).lines(),
                    w: c,
                    first: Value::Null,
                    back: VecDeque::new(),
                };
                me.send(&format!(r#"{{"type":"hello","client":"{who}"}}"#))
                    .await;
                me.first = me.until(|v| v["type"] == "state").await;
                return me;
            }
            spectra_rt::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("the service listens");
    }

    async fn send(&mut self, s: &str) {
        self.w.write_all(format!("{s}\n").as_bytes()).await.unwrap();
    }

    /// The next line, never waiting unbounded.
    async fn next(&mut self) -> Value {
        if let Some(v) = self.back.pop_front() {
            return v;
        }
        let l = spectra_rt::time::timeout(Duration::from_secs(10), self.l.next_line())
            .await
            .expect("a line within 10 s")
            .unwrap()
            .expect("open");
        serde_json::from_str(&l).unwrap()
    }

    async fn until(&mut self, f: impl Fn(&Value) -> bool) -> Value {
        loop {
            let v = self.next().await;
            if f(&v) {
                return v;
            }
        }
    }

    /// Sends and waits for its `vault_done`; the lines before it stay.
    async fn ask(&mut self, s: &str) -> Value {
        self.send(s).await;
        let mut seen = Vec::new();
        loop {
            let v = self.next().await;
            if v["type"] == "vault_done" {
                for x in seen.into_iter().rev() {
                    self.back.push_front(x);
                }
                return v;
            }
            seen.push(v);
        }
    }

    /// The next state whose sign-in is at `step`. It stays for the next
    /// `until`: the same state may also carry what that waits for (the
    /// account signed in).
    async fn step(&mut self, step: &str) -> Value {
        let v = self
            .until(|v| v["type"] == "state" && v["vault"]["signin"]["step"] == step)
            .await;
        self.back.push_front(v.clone());
        v["vault"].clone()
    }
}

fn account<'a>(v: &'a Value, name: &str) -> Option<&'a Value> {
    v["accounts"].as_array()?.iter().find(|a| a["name"] == name)
}

#[spectra_rt::test]
async fn add_sign_in_out_remove_and_the_shell_never_sends_secrets() {
    let t = tempfile::tempdir().unwrap();
    let sock = t.path().join("s-vault");
    let cfg = t.path().join("vault.toml");
    std::fs::write(
        &cfg,
        "[[accounts]]\nname = \"work\"\nserver = \"http://127.0.0.1:2\"\nemail = \"w@x\"\n",
    )
    .unwrap();
    let src = Source::App(cfg);
    let store = Arc::new(MemStore::default());
    let provider = FakeProvider::default()
        .with_user(
            "a@x",
            "pw-a",
            r#"[{"id":"1","name":"Forge","password":"s"}]"#,
        )
        .with_user("w@x", "pw-w", "[]");
    provider
        .server
        .lock()
        .unwrap()
        .users
        .get_mut("a@x")
        .unwrap()
        .2 = Some("123456".into());
    let (s2, st2) = (sock.clone(), store.clone());
    std::thread::spawn(move || {
        let o = Opts {
            socket: s2,
            ssh_socket: None,
            store: st2,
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

    // The shell: sees the declared account, may not send secrets.
    let mut shell = Client::new(&sock, "shell").await;
    let st = shell.first.clone();
    let work = account(&st["vault"], "work").expect("declared account listed");
    assert_eq!(work["source"], "config");
    assert_eq!(work["managed_by"], "vault.toml");
    assert_eq!(work["login"], "needed");
    assert_eq!(work["status"], "locked");
    assert_eq!(work["kind"], "bitwarden");
    for m in [
        r#"{"type":"account_add","req":"1","form":{"name":"home","server":"http://127.0.0.1:1","email":"a@x","password":"pw-a"}}"#,
        r#"{"type":"account_login","req":"1","account":"work"}"#,
        r#"{"type":"account_answer","req":"1","code":"123456"}"#,
    ] {
        let d = shell.ask(m).await;
        assert_eq!(
            (d["ok"].as_bool(), d["error"].as_str()),
            (Some(false), Some("not_allowed")),
            "{m}"
        );
    }
    shell
        .send(r#"{"type":"login","name":"home","server":"http://127.0.0.1:1","email":"a@x","password":"pw-a"}"#)
        .await;
    let f = shell.until(|v| v["type"] == "failed").await;
    assert!(f["error"].as_str().unwrap().contains("not allowed"), "{f}");
    shell
        .send(r#"{"type":"pin","account":"work","pin":"1234"}"#)
        .await;
    shell
        .until(|v| v["type"] == "failed" && v["op"] == "pin")
        .await;
    assert!(store.roster.lock().unwrap().added.is_empty());

    // The CLI adds one: the authenticator code (wrong, then right).
    let mut cli = Client::new(&sock, "cli").await;
    let d = cli
        .ask(r#"{"type":"account_add","req":"a","form":{"name":"home","server":"http://127.0.0.1:1","email":"A@x","password":"pw-a"}}"#)
        .await;
    assert_eq!(
        (d["req"].as_str(), d["ok"].as_bool()),
        (Some("a"), Some(true)),
        "{d}"
    );
    let v = cli.step("code").await;
    assert_eq!(v["signin"]["code_kind"], "totp");
    assert_eq!(v["signin"]["account"], "home");
    cli.ask(r#"{"type":"account_answer","req":"b","code":"000000"}"#)
        .await;
    let v = cli
        .until(|v| v["vault"]["signin"]["hint"] == "wrong code, try again")
        .await;
    assert_eq!(v["vault"]["signin"]["step"], "code");
    cli.ask(r#"{"type":"account_answer","req":"c","code":"123456"}"#)
        .await;
    cli.step("done").await;
    let v = cli
        .until(|v| account(&v["vault"], "home").is_some_and(|a| a["status"] == "unlocked"))
        .await;
    let home = account(&v["vault"], "home").unwrap();
    assert_eq!(
        (home["source"].as_str(), home["login"].as_str()),
        (Some("app"), Some("ok"))
    );
    assert_eq!(home["email"], "a@x");
    let ro = store.roster().unwrap();
    assert_eq!(ro.find("home").unwrap().fields["url"], "http://127.0.0.1:1");
    // Nothing secret in the state, ever.
    assert!(!v.to_string().contains("pw-a") && !v.to_string().contains("123456"));
    // A taken name.
    let d = cli
        .ask(r#"{"type":"account_add","req":"x","form":{"name":"work","server":"bitwarden.com","email":"w@x"}}"#)
        .await;
    assert_eq!(d["error"], "taken");

    // The declared one signs in: its password asked as a step.
    let d = cli
        .ask(r#"{"type":"account_login","req":"d","account":"work"}"#)
        .await;
    assert_eq!(d["ok"], true);
    let v = cli.step("secret").await;
    assert_eq!(v["signin"]["field"], "password");
    cli.ask(r#"{"type":"account_answer","req":"e","field":"password","secret":"pw-w"}"#)
        .await;
    cli.step("done").await;
    let v = cli
        .until(|v| account(&v["vault"], "work").is_some_and(|a| a["login"] == "ok"))
        .await;
    assert_eq!(account(&v["vault"], "work").unwrap()["source"], "config");
    // Kept as keys only: the declared account never enters accounts.json.
    assert!(store.roster().unwrap().find("work").is_none());
    assert!(store.load().unwrap().iter().any(|r| r.name == "work"));

    // A declared one can't be removed, only signed out.
    let d = cli
        .ask(r#"{"type":"account_remove","req":"f","account":"work"}"#)
        .await;
    assert_eq!(d["error"], "in_config");
    let d = shell
        .ask(r#"{"type":"account_logout","req":"g","account":"work"}"#)
        .await;
    assert_eq!(d["ok"], true);
    let v = cli
        .until(|v| account(&v["vault"], "work").is_some_and(|a| a["login"] == "needed"))
        .await;
    assert_eq!(account(&v["vault"], "work").unwrap()["status"], "locked");
    // Signed out: no unlock until it signs in again.
    cli.send(r#"{"type":"unlock","account":"work","secret":"pw-w"}"#)
        .await;
    cli.until(|v| v["type"] == "failed" && v["op"] == "unlock")
        .await;
    // An app account is removed.
    let d = shell
        .ask(r#"{"type":"account_remove","req":"h","account":"home"}"#)
        .await;
    assert_eq!(d["ok"], true);
    cli.until(|v| v["type"] == "state" && account(&v["vault"], "home").is_none())
        .await;
    assert!(store.roster().unwrap().added.is_empty());
    assert!(store.load().unwrap().iter().all(|r| r.name != "home"));

    // Test connection (nothing answers there).
    let d = shell
        .ask(r#"{"type":"account_test","req":"i","form":{"name":"n","server":"http://127.0.0.1:9"}}"#)
        .await;
    assert_eq!(d["ok"], true);
    let v = shell.until(|v| v["vault"]["check"]["step"] == "done").await;
    assert_eq!(v["vault"]["check"]["ok"], false);
    assert_eq!(v["vault"]["check"]["problem"], "connection");
    shell.send(r#"{"type":"quit"}"#).await;
}
