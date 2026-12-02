//! The AT-SPI adapter against a real app on a private Xvfb and a private
//! accessibility bus (tools/vault-test/atspi.sh sets them up and runs this
//! with the env below). Without `SPECTRA_VAULT_ATSPI_PID` it does nothing.
//!   SPECTRA_VAULT_ATSPI_PID   the app's pid
//!   SPECTRA_VAULT_ATSPI_WANT  password | text
//!   SPECTRA_VAULT_ATSPI_HOST  the page host to expect (browsers), if any

use std::time::Duration;

use super::AtSpi;
use crate::autofill::field::{FieldKind, FieldProbe};

#[spectra_rt::test]
async fn focused_field_of_a_real_app() {
    let Some(pid) = std::env::var("SPECTRA_VAULT_ATSPI_PID")
        .ok()
        .and_then(|p| p.parse::<u32>().ok())
    else {
        return;
    };
    let want = match std::env::var("SPECTRA_VAULT_ATSPI_WANT").as_deref() {
        Ok("text") => FieldKind::Text,
        _ => FieldKind::Password,
    };
    let host = std::env::var("SPECTRA_VAULT_ATSPI_HOST")
        .ok()
        .filter(|h| !h.is_empty());
    // The budget of a real fill; a first call may also start the bus.
    let probe = AtSpi::default();
    let mut got = probe.focused(pid).await;
    if got.kind == FieldKind::Unknown {
        got = probe.focused(pid).await;
    }
    eprintln!("at-spi: {got:?}");
    assert_eq!(got.kind, want);
    assert_eq!(got.host, host);
    // Another pid: nothing, quickly.
    let t = std::time::Instant::now();
    let none = probe.focused(1).await;
    assert_eq!(none.kind, FieldKind::Unknown);
    assert!(t.elapsed() < Duration::from_millis(400));
}

/// The focus watcher against the real app: with
/// `SPECTRA_VAULT_ATSPI_WATCH=1` it listens up to 15 s while the script
/// moves the focus (Shift+Tab to the user name, Tab back): a focus on the
/// password field with its extents and the app's pid, and one on the user
/// name entry with the password field nearby.
#[spectra_rt::test]
async fn watcher_sees_login_fields_of_a_real_app() {
    use super::wire::{ROLE_ENTRY, ROLE_PASSWORD_TEXT, ROLE_TEXT};
    use crate::autofill::atspi::watch::{Event, run};
    if std::env::var("SPECTRA_VAULT_ATSPI_WATCH").as_deref() != Ok("1") {
        return;
    }
    let pid: u32 = std::env::var("SPECTRA_VAULT_ATSPI_PID")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    let (tx, mut rx) = spectra_rt::sync::mpsc::unbounded_channel();
    let w = spectra_rt::spawn(run(tx));
    let (mut password, mut username) = (false, false);
    let _ = spectra_rt::time::timeout(Duration::from_secs(15), async {
        while let Some(ev) = rx.recv().await {
            if let Event::Focus(f) = ev {
                eprintln!(
                    "watch: role {} near {} extents {:?} pid ok {}",
                    f.role,
                    f.password_near,
                    f.extents,
                    f.pid == pid
                );
                let placed = f.extents.2 > 0 && f.extents.3 > 0 && f.pid == pid;
                if f.role == ROLE_PASSWORD_TEXT && placed {
                    // Asked again (`pending`): the same place.
                    use crate::autofill::field::FieldProbe;
                    let again = super::AtSpi::default().extents(&f.object).await;
                    eprintln!("watch: extents asked again {again:?}");
                    assert_eq!(again, Some(f.extents));
                    password = true;
                }
                if (f.role == ROLE_ENTRY || f.role == ROLE_TEXT) && f.password_near && placed {
                    username = true;
                }
                if password && username {
                    return;
                }
            }
        }
    })
    .await;
    w.abort();
    assert!(password, "no focus on the password field");
    assert!(
        username,
        "no focus on the user name with the password nearby"
    );
}

/// What the watcher costs while the user types in a field that is no login
/// field (`SPECTRA_VAULT_ATSPI_COST=<seconds>`): it only listens; the
/// script reads its CPU time and wakeups from /proc and counts the bus.
#[spectra_rt::test]
async fn watcher_cost_while_typing() {
    use crate::autofill::atspi::watch::run;
    let Some(secs) = std::env::var("SPECTRA_VAULT_ATSPI_COST")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
    else {
        return;
    };
    let (tx, mut rx) = spectra_rt::sync::mpsc::unbounded_channel();
    let w = spectra_rt::spawn(run(tx));
    let mut events = 0;
    let _ = spectra_rt::time::timeout(Duration::from_secs(secs), async {
        while rx.recv().await.is_some() {
            events += 1;
        }
    })
    .await;
    w.abort();
    eprintln!("cost: {events} focus events in {secs} s");
}
