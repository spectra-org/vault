//! The bubble's round in a real Firefox (Zen's engine) without the
//! extension (tools/vault-test/atspi.sh firefox-bubble): the real watcher's
//! events into `Core`, the bubble on the user name, "Other logins…" (the
//! keyboard to the bubble: another X window takes the focus, as the sheets
//! app's layer does, its entry focused), the page's login picked, the
//! keyboard back to Firefox: the login must be typed.
//!   SPECTRA_VAULT_ATSPI_FF=1       run
//!   SPECTRA_VAULT_ATSPI_PID        Firefox's pid
//!   SPECTRA_VAULT_ATSPI_AWAY/BACK  X window ids: the bubble's stand-in, Firefox
//!   SPECTRA_VAULT_ATSPI_ORIGIN     the page's origin (http://127.0.0.1:<port>)

use std::time::{Duration, Instant};

use spectra_vault_core::sheet::{Answer, Sheet};

use super::qute_live_tests::{next_sheet, xfocus};
use crate::autofill::atspi::watch::{Event, run};
use crate::autofill::field::FieldProbe;

#[spectra_rt::test]
async fn firefox_bubble_search_and_fill() {
    if std::env::var("SPECTRA_VAULT_ATSPI_FF").as_deref() != Ok("1") {
        return;
    }
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let pid: u32 = env("SPECTRA_VAULT_ATSPI_PID").parse().unwrap_or(0);
    let (away, back) = (
        env("SPECTRA_VAULT_ATSPI_AWAY"),
        env("SPECTRA_VAULT_ATSPI_BACK"),
    );
    let origin = env("SPECTRA_VAULT_ATSPI_ORIGIN");
    let items = format!(
        r#"[{{"id":"9","name":"Local","username":"octo","password":"pw-octo","uris":["{origin}/login"]}}]"#
    );
    let r = crate::autofill::tests::rig_pid("zen", pid, &items).await;
    let mut sheets = r.core.sheets.subscribe();
    let (tx, mut rx) = spectra_rt::sync::mpsc::unbounded_channel();
    let w = spectra_rt::spawn(run(tx));
    let core = r.core.clone();
    let t0 = Instant::now();
    let ms = move || t0.elapsed().as_millis();
    // The event order Firefox sends, for the log.
    let feed = spectra_rt::spawn(async move {
        while let Some(ev) = rx.recv().await {
            match &ev {
                Event::Focus(f) => eprintln!(
                    "ff: {:>5} ms focus {} role {} {}",
                    ms(),
                    if f.pid == pid { "app" } else { "other" },
                    f.role,
                    f.object.1
                ),
                Event::Blur(o) => eprintln!("ff: {:>5} ms blur {}", ms(), o.1),
            }
            core.autofill_event(ev).await;
        }
    });
    // The script moves the focus to the user name now.
    let (id, sheet) = next_sheet(&mut sheets, "the bubble").await;
    let Sheet::Autofill { field, choices, .. } = sheet else {
        panic!("not the bubble: {sheet:?}");
    };
    eprintln!("ff: bubble: field {field}, {} logins", choices.len());
    assert_eq!(field, "username");
    let target = r.core.autofill.lock().unwrap().last.clone().unwrap();
    eprintln!("ff: the field {}", target.object.1);
    // "Other logins…": the keyboard to the bubble, a search pick.
    r.core.sheet_answer(
        id,
        Answer {
            ok: true,
            choice: "other".into(),
            ..Default::default()
        },
    );
    let (pick, _) = next_sheet(&mut sheets, "Other logins…").await;
    xfocus(&away);
    spectra_rt::time::sleep(Duration::from_millis(800)).await;
    let probe = super::AtSpi::default();
    eprintln!(
        "ff: {:>5} ms away: the field holds the focus: {:?}",
        ms(),
        probe.holds_focus(&target.object).await
    );
    r.core.sheet_answer(
        pick,
        Answer {
            ok: true,
            choice: "personal:9|fill".into(),
            ..Default::default()
        },
    );
    // The bubble's layer goes: the keyboard comes back to Firefox.
    spectra_rt::time::sleep(Duration::from_millis(100)).await;
    xfocus(&back);
    eprintln!("ff: {:>5} ms back", ms());
    for _ in 0..20 {
        spectra_rt::time::sleep(Duration::from_millis(100)).await;
        if r.keys.0.lock().unwrap().len() >= 3 {
            break;
        }
        eprintln!(
            "ff: {:>5} ms the field holds the focus: {:?}",
            ms(),
            probe.holds_focus(&target.object).await
        );
    }
    w.abort();
    feed.abort();
    let keys = r.keys.0.lock().unwrap().clone();
    eprintln!("ff: typed {} parts", keys.len());
    assert_eq!(keys, ["octo", "<Tab>", "pw-octo"]);
    let mut again = 0;
    while let Ok(m) = sheets.try_recv() {
        if matches!(m, spectra_vault_core::protocol::ServerMsg::Sheet { .. }) {
            again += 1;
        }
    }
    assert_eq!(again, 0, "the field's return opened the bubble again");
}
