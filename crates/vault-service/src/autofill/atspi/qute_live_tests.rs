//! The bubble's whole round in a real qutebrowser (tools/vault-test/atspi.sh
//! qutebrowser): the real watcher's events into `Core` (fake accounts and
//! provider, the app's pid as the focused window), then "Other logins…",
//! the keyboard going to the bubble (another X window takes the focus, as
//! the sheets app's layer does), a login picked in the search, the
//! keyboard back: the login must be typed; with the bridge (its hook in
//! config.py) filled by the DOM instead, nothing typed.
//!   SPECTRA_VAULT_ATSPI_QUTE=1     run
//!   SPECTRA_VAULT_ATSPI_PID        qutebrowser's pid
//!   SPECTRA_VAULT_ATSPI_AWAY/BACK  X window ids: the bubble's stand-in, qutebrowser
//!   SPECTRA_VAULT_ATSPI_ORIGIN     the origin the bridge hook reports (its round: the page's login)

use std::time::Duration;

use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::{Answer, Sheet};

use crate::autofill::atspi::watch::run;

pub(super) fn xfocus(id: &str) {
    let _ = std::process::Command::new("xdotool")
        .args(["windowfocus", id])
        .status();
}

pub(super) async fn next_sheet(
    rx: &mut spectra_rt::sync::broadcast::Receiver<ServerMsg>,
    what: &str,
) -> (u64, Sheet) {
    spectra_rt::time::timeout(Duration::from_secs(15), async {
        loop {
            if let Ok(ServerMsg::Sheet { id, sheet }) = rx.recv().await {
                return (id, sheet);
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no sheet: {what}"))
}

#[spectra_rt::test]
async fn qutebrowser_bubble_search_and_fill() {
    if std::env::var("SPECTRA_VAULT_ATSPI_QUTE").as_deref() != Ok("1") {
        return;
    }
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let pid: u32 = env("SPECTRA_VAULT_ATSPI_PID").parse().unwrap_or(0);
    let (away, back) = (
        env("SPECTRA_VAULT_ATSPI_AWAY"),
        env("SPECTRA_VAULT_ATSPI_BACK"),
    );
    let origin = env("SPECTRA_VAULT_ATSPI_ORIGIN");
    // The fake logins plus one for the local GitHub-shaped page.
    let local = if origin.is_empty() {
        "http://127.0.0.1:1".to_string()
    } else {
        origin.clone()
    };
    let items = format!(
        r#"[{},{{"id":"9","name":"Local GitHub","username":"octo","password":"pw-octo","uris":["{local}/login"]}}]"#,
        crate::autofill::tests::ITEMS
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
    );
    let r = crate::autofill::tests::rig_pid("org.qutebrowser.qutebrowser", pid, &items).await;
    let mut sheets = r.core.sheets.subscribe();
    let (tx, mut rx) = spectra_rt::sync::mpsc::unbounded_channel();
    let w = spectra_rt::spawn(run(tx));
    let core = r.core.clone();
    let feed = spectra_rt::spawn(async move {
        while let Some(ev) = rx.recv().await {
            core.autofill_event(ev).await;
        }
    });
    // The script moves the focus to the user name now.
    let (id, sheet) = next_sheet(&mut sheets, "the bubble").await;
    let Sheet::Autofill {
        field,
        choices,
        more,
        host,
        ..
    } = sheet
    else {
        panic!("not the bubble: {sheet:?}");
    };
    eprintln!(
        "qute: bubble: field {field}, host {host:?}, {} logins, {more} more",
        choices.len()
    );
    assert_eq!(field, "username");
    let (item, typed) = if origin.is_empty() {
        // No page: a pick in "Other logins…", typed.
        assert!(choices.is_empty());
        ("personal:1", vec!["alice", "<Tab>", "pw-ex"])
    } else {
        // The bridge said the page: its login, first and alone; the pick is
        // filled by the DOM (the bridge waits for the focus to come back),
        // nothing typed.
        assert_eq!(host, "127.0.0.1");
        let ids: Vec<&str> = choices.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["personal:9"]);
        ("personal:9", vec![])
    };
    // "Other logins…": the keyboard to the bubble, a search pick.
    r.core.sheet_answer(
        id,
        Answer {
            ok: true,
            choice: "other".into(),
            ..Default::default()
        },
    );
    let (pick, sheet) = next_sheet(&mut sheets, "Other logins…").await;
    assert!(matches!(sheet, Sheet::Autofill { expanded: true, .. }));
    xfocus(&away);
    spectra_rt::time::sleep(Duration::from_millis(800)).await;
    r.core.sheet_answer(
        pick,
        Answer {
            ok: true,
            choice: format!("{item}|fill"),
            ..Default::default()
        },
    );
    // The bubble's layer goes: the keyboard comes back to qutebrowser.
    spectra_rt::time::sleep(Duration::from_millis(100)).await;
    xfocus(&back);
    for _ in 0..100 {
        if r.keys.0.lock().unwrap().len() >= typed.len().max(1) {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(30)).await;
    }
    // Until the fill ended (a DOM fill types nothing).
    for _ in 0..100 {
        if r.core
            .autofill
            .lock()
            .unwrap()
            .quiet_until
            .is_some_and(|q| q < std::time::Instant::now() + Duration::from_secs(2))
        {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(50)).await;
    }
    w.abort();
    feed.abort();
    let keys = r.keys.0.lock().unwrap().clone();
    eprintln!("qute: typed {} parts", keys.len());
    assert_eq!(keys, typed);
}
