//! The watcher at a session's start: started before the accessibility bus exists,
//! it attaches once the bus appears, and registers its focus event once a
//! registry owns its name (late, or restarted). A private dbus-daemon
//! stands in for the bus (skipped without one on PATH); a fake registry
//! records `RegisterEvent`.

use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::watch::run_at;

struct Bus(Child);

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A bare bus: no service directories, so nothing is ever activated.
fn start_bus(path: &std::path::Path) -> Option<Bus> {
    let conf = path.with_extension("conf");
    std::fs::write(
        &conf,
        format!(
            r#"<busconfig><type>session</type><listen>unix:path={}</listen>
<policy context="default"><allow send_destination="*"/><allow own="*"/><allow eavesdrop="true"/></policy>
</busconfig>"#,
            path.display()
        ),
    )
    .ok()?;
    let child = Command::new("dbus-daemon")
        .args(["--nofork", "--nopidfile"])
        .arg(format!("--config-file={}", conf.display()))
        .env_remove("DBUS_SESSION_BUS_ADDRESS")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    Some(Bus(child))
}

#[derive(Clone, Default)]
struct Registry(Arc<Mutex<Vec<String>>>);

#[zbus::interface(name = "org.a11y.atspi.Registry")]
impl Registry {
    async fn register_event(&self, event: String, _props: Vec<String>, _app: String) {
        self.0.lock().unwrap().push(event);
    }
}

async fn until(what: impl Fn() -> bool, ms: u64) -> bool {
    for _ in 0..ms / 50 {
        if what() {
            return true;
        }
        spectra_rt::time::sleep(Duration::from_millis(50)).await;
    }
    what()
}

#[spectra_rt::test]
async fn attaches_when_the_bus_and_the_registry_come_later() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a11y");
    let address = format!("unix:path={}", path.display());
    let (tx, _rx) = spectra_rt::sync::mpsc::unbounded_channel();
    let watcher = spectra_rt::spawn(run_at(tx, Some(address.clone())));
    // No bus yet: the watcher keeps trying.
    spectra_rt::time::sleep(Duration::from_millis(600)).await;
    let Some(_bus) = start_bus(&path) else {
        eprintln!("no dbus-daemon on PATH: skipped");
        watcher.abort();
        return;
    };
    assert!(until(|| path.exists(), 3000).await, "the bus is up");
    // The bus is up, the registry not yet: then it comes.
    spectra_rt::time::sleep(Duration::from_millis(800)).await;
    let calls = Registry::default();
    let seen = calls.0.clone();
    let _registry = zbus::connection::Builder::address(address.as_str())
        .name("org.a11y.atspi.Registry")
        .serve_at("/org/a11y/atspi/registry", calls)
        .build()
        .await
        .unwrap();
    assert!(
        until(|| !seen.lock().unwrap().is_empty(), 8000).await,
        "registered once the registry owns its name"
    );
    assert_eq!(seen.lock().unwrap()[0], "object:state-changed:focused");
    watcher.abort();
}
