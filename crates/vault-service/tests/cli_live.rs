//! The CLI as the user runs it (the PIN report): the real
//! `spectra-vault` binary against a throwaway Vaultwarden on 127.0.0.1,
//! with a temp socket, state and config; secrets piped in. Runs when
//! `SPECTRA_TEST_VAULTWARDEN` is set (tools/vault-test/run.sh), else passes.

use std::io::Write;
use std::process::{Command, Stdio};

use spectra_vault::bitwarden::testkit::{self, Vaultwarden};

struct Env {
    dir: tempfile::TempDir,
}

impl Env {
    fn run(&self, args: &[&str], stdin: &str) -> (bool, String) {
        let d = self.dir.path();
        let mut c = Command::new(env!("CARGO_BIN_EXE_spectra-vault"))
            .args(args)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", d.join("home"))
            .env("XDG_RUNTIME_DIR", d)
            .env("XDG_STATE_HOME", d.join("state"))
            .env("XDG_CONFIG_HOME", d.join("config"))
            .env("SPECTRA_SOCKET", d.join("s"))
            .env("SPECTRA_VAULT", env!("CARGO_BIN_EXE_spectra-vault"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        c.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
        let o = c.wait_with_output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        );
        let log =
            std::fs::read_to_string(d.join("state/spectra/vault/service.log")).unwrap_or_default();
        (
            o.status.success(),
            format!("{text}\n--- service.log:\n{log}"),
        )
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = self.run(&["quit"], "");
    }
}

#[test]
fn cli_login_pin_lock_unlock_pin() {
    let Some(vw) = Vaultwarden::start() else {
        eprintln!("SPECTRA_TEST_VAULTWARDEN not set: skipped");
        return;
    };
    let s = vw.url.clone();
    testkit::register(&s, "dave@test.local", "correct horse dave").unwrap();
    let e = Env {
        dir: tempfile::Builder::new()
            .prefix("vc")
            .tempdir_in("/tmp")
            .unwrap(),
    };
    let (ok, out) = e.run(
        &["login", &s, "dave@test.local", "--name", "personal"],
        "correct horse dave\n",
    );
    assert!(ok, "{out}");
    let (ok, out) = e.run(&["pin", "set", "personal"], "2468\n");
    assert!(ok, "{out}");
    let (ok, out) = e.run(&["status"], "");
    assert!(ok && out.contains("PIN"), "{out}");
    let (ok, out) = e.run(&["lock"], "");
    assert!(ok, "{out}");
    let (ok, out) = e.run(&["unlock", "personal", "--pin"], "1111\n");
    assert!(!ok && out.contains("wrong PIN"), "{out}");
    let (ok, out) = e.run(&["unlock", "--pin"], "2468\n");
    assert!(ok && out.contains("unlocked"), "{out}");
    // A new service reads the PIN from disk.
    let (ok, out) = e.run(&["quit"], "");
    assert!(ok, "{out}");
    let (ok, out) = e.run(&["unlock", "personal", "--pin"], "2468\n");
    assert!(ok && out.contains("unlocked"), "{out}");
}
