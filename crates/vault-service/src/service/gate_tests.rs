//! The SSH gate on `Core` with fakes: SS1 through a sheets
//! client (allow for this session lasts until the vault locks; deny), VS1
//! through a shell client (`[vault.ssh] ask = "shell"`).

use std::sync::Arc;
use std::time::Duration;

use spectra_vault_core::config::parse_vault_toml;
use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::{Answer, Sheet};

use super::decide;
use crate::accounts::MemStore;
use crate::output::clipboard::FakeClipboard;
use crate::output::typer::{FocusProbe, Typer};
use crate::secret::Secret;
use crate::service::core::{Core, Deps};
use crate::ssh::agent::Ask;
use crate::vault::Vault;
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

fn core(toml: &str) -> Arc<Core> {
    Core::new(
        Vault::load(Arc::new(MemStore::default())).unwrap(),
        parse_vault_toml(toml).unwrap(),
        Deps {
            provider: Arc::new(FakeProvider::default()),
            clipboard: Arc::new(FakeClipboard::default()),
            typer: Arc::new(NoType),
            focus: Arc::new(NoFocus),
            keyring: Arc::new(spectra_secret::FakeStore::default()),
            sheets_app: Arc::new(crate::service::sheets::NoSheetsApp),
            reader: Arc::new(crate::fingerprint::NoReader),
        },
    )
}

fn ask() -> Ask {
    Ask {
        key_id: "personal:9".into(),
        key: "git key".into(),
        account: "personal".into(),
        fingerprint: "SHA256:abc".into(),
        program: "ssh".into(),
        host_key: String::new(),
    }
}

/// Answers the next sheet with `ok`, `remember`; returns it.
async fn answer_sheet(
    core: &Core,
    rx: &mut spectra_rt::sync::broadcast::Receiver<ServerMsg>,
    ok: bool,
    remember: bool,
) -> Sheet {
    loop {
        if let ServerMsg::Sheet { id, sheet } = rx.recv().await.unwrap() {
            core.sheet_answer(
                id,
                Answer {
                    ok,
                    remember,
                    ..Default::default()
                },
            );
            return sheet;
        }
    }
}

#[spectra_rt::test]
async fn ss1_asks_in_the_sheet_and_a_session_lasts_until_the_lock() {
    let c = core("[ssh]\nenable = true\n");
    let mut rx = c.sheets.subscribe();
    let wait = Duration::from_secs(5);

    let c2 = c.clone();
    let d = spectra_rt::spawn(async move { decide(&c2, ask(), wait).await });
    let s = answer_sheet(&c, &mut rx, true, true).await;
    assert!(d.await.unwrap(), "allowed");
    match s {
        Sheet::Ssh {
            key,
            account,
            fingerprint,
            program,
            timeout_s,
            ..
        } => {
            assert_eq!(
                (
                    key.as_str(),
                    account.as_str(),
                    fingerprint.as_str(),
                    program.as_str()
                ),
                ("git key", "personal", "SHA256:abc", "ssh")
            );
            assert_eq!(timeout_s, 5);
        }
        other => panic!("{other:?}"),
    }
    // For this session: no second question.
    assert!(decide(&c, ask(), wait).await);
    assert!(
        c.ssh_allowed.lock().unwrap()["personal:9"].is_none(),
        "until the lock"
    );

    // Allow once and deny do not stick.
    c.ssh_allowed.lock().unwrap().clear();
    let c2 = c.clone();
    let d = spectra_rt::spawn(async move { decide(&c2, ask(), wait).await });
    answer_sheet(&c, &mut rx, true, false).await;
    assert!(d.await.unwrap());
    assert!(c.ssh_allowed.lock().unwrap().is_empty());
    let c2 = c.clone();
    let d = spectra_rt::spawn(async move { decide(&c2, ask(), wait).await });
    answer_sheet(&c, &mut rx, false, true).await;
    assert!(!d.await.unwrap(), "denied");
    assert!(c.ssh_allowed.lock().unwrap().is_empty());
}

#[spectra_rt::test]
async fn vs1_asks_the_shell_when_configured() {
    let c = core("[ssh]\nenable = true\nask = \"shell\"\n");
    let mut sheets = c.sheets.subscribe();
    let mut ev = c.events.subscribe();
    let c2 = c.clone();
    let d = spectra_rt::spawn(async move { decide(&c2, ask(), Duration::from_secs(5)).await });
    let id = loop {
        if let ServerMsg::SshAsk { id, key, .. } = ev.recv().await.unwrap() {
            assert_eq!(key, "git key");
            break id;
        }
    };
    let tx = c.asks.lock().unwrap().remove(&id).unwrap();
    tx.send((true, false)).unwrap();
    assert!(d.await.unwrap());
    assert!(
        spectra_rt::time::timeout(Duration::from_millis(50), sheets.recv())
            .await
            .is_err(),
        "no sheet in shell mode"
    );
}
