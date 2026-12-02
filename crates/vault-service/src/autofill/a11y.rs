//! The session's accessibility switch: `org.a11y.Status
//! IsEnabled` on `org.a11y.Bus` (session bus). Apps read it at their start
//! and only then expose their fields (GTK, Qt, Firefox, Chromium with it
//! asked). With `[autofill] accessibility` the vault turns it on while
//! autofill is on, and back off when autofill (or the option) is turned
//! off, only if it was the one that turned it on: a marker file in the
//! vault state dir remembers that across restarts. The bus launcher keeps
//! the switch in dconf (`org.gnome.desktop.interface
//! toolkit-accessibility`), so from the next login on it is on before any
//! app starts; apps already running when it first turns on need a
//! restart. At a session's start the bus may not be there yet: tried
//! again, backing off, until it answers.

use std::path::Path;

const DEST: &str = "org.a11y.Bus";
const PATH: &str = "/org/a11y/bus";
const IFACE: &str = "org.a11y.Status";

async fn get(c: &zbus::Connection) -> zbus::Result<bool> {
    let p = zbus::fdo::PropertiesProxy::new(c, DEST, PATH).await?;
    let v = p
        .get(IFACE.try_into().expect("an interface name"), "IsEnabled")
        .await?;
    Ok(bool::try_from(v).unwrap_or(false))
}

async fn set(c: &zbus::Connection, on: bool) -> zbus::Result<()> {
    let p = zbus::fdo::PropertiesProxy::new(c, DEST, PATH).await?;
    p.set(
        IFACE.try_into().expect("an interface name"),
        "IsEnabled",
        &zbus::Variant::from(on),
    )
    .await
    .map_err(Into::into)
}

/// Makes the switch match `want` (autofill and its accessibility option
/// on); `marker`: the file that says the vault turned it on.
pub async fn apply(want: bool, marker: &Path) {
    let mut tries = 0;
    loop {
        match try_apply(want, marker).await {
            Ok(()) => {
                super::atspi::connect::clear_once("a11y-switch");
                return;
            }
            Err(e) => super::atspi::connect::log_once(
                "a11y-switch",
                &format!("accessibility switch not reachable yet ({e:#}); trying again"),
            ),
        }
        spectra_rt::time::sleep(super::atspi::connect::backoff(tries)).await;
        tries += 1;
    }
}

async fn try_apply(want: bool, marker: &Path) -> anyhow::Result<()> {
    let c = zbus::Connection::session().await?;
    let on = get(&c).await?;
    if want && !on {
        set(&c, true).await?;
        if let Some(d) = marker.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(
            marker,
            b"the vault turned org.a11y.Status IsEnabled on (autofill)\n",
        );
        eprintln!(
            "vault: autofill: turned the session's accessibility on (apps started from now on expose their fields; running ones need a restart)"
        );
    } else if !want && on && marker.exists() {
        set(&c, false).await?;
        let _ = std::fs::remove_file(marker);
        eprintln!("vault: autofill: turned the session's accessibility back off");
    }
    Ok(())
}
