//! The vault's sheets app: `qs -p <shell dir>/vault-sheets.qml`,
//! the small Quickshell process that shows the service's questions (unlock,
//! passkeys, which login, SSH), so a master password
//! or PIN never passes the shell. The service starts it (port
//! [`SheetsApp`]) when it has a question and no sheets client is connected;
//! the app connects back as client "sheets" and quits by itself.
//!
//! The shell dir: `SPECTRA_VAULT_SHELL`, else beside the binary (the
//! package's `../share/spectra-vault/shell`, the repo's `shell`
//! from target/debug), else `shell` under the current dir. Its
//! qs: `SPECTRA_QS` (the package's wrapper), else as `spectra-qsapp` finds
//! one (a running app's, PATH, the dev shell's baked in). Started detached
//! with the service's environment (its socket and XDG dirs), output to
//! `sheets.log` in the vault state dir; one start at a time.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use anyhow::Context;
use spectra_qsapp::Spec;
use spectra_vault_core::launch;

use crate::service::sheets::{CONNECT, SheetsApp};

/// Where the app is and how it is asked (`qs ipc … call vaultsheets quit`).
pub const SPEC: Spec = Spec {
    name: "vault sheets app",
    entry: "vault-sheets.qml",
    target: "vaultsheets",
    shell_id: "spectra-vault-sheets",
    shell_dir_env: "SPECTRA_VAULT_SHELL",
    beside: &["../share/spectra-vault/shell", "../../shell"],
    fallback: "shell",
    service_env: "SPECTRA_VAULT",
};

/// How the app process is started (a fake in tests).
pub trait Runner: Send + Sync {
    fn spawn(&self, qs: &Path, entry: &Path, log: &Path) -> std::io::Result<u32>;
    /// Whether a started app still runs (the spawner reaps it, so /proc/<pid> goes with it).
    fn alive(&self, pid: u32) -> bool {
        Path::new(&format!("/proc/{pid}")).exists()
    }
}

/// Detached, its own session, output appended to the log.
pub struct Detached;

impl Runner for Detached {
    fn spawn(&self, qs: &Path, entry: &Path, log: &Path) -> std::io::Result<u32> {
        let entry = entry.to_string_lossy();
        launch::spawn_detached(qs, &["-p", &entry], log)
    }
}

/// The real [`SheetsApp`]: starts the app, at most once per [`CONNECT`]
/// while it still runs (a start under way is not repeated while the app is
/// still loading; one that quit, e.g. after a typed secret, starts again).
pub struct QsSheets<R: Runner = Detached> {
    runner: R,
    dir: PathBuf,
    log: PathBuf,
    qs: Option<PathBuf>,
    last: Mutex<Option<(Instant, u32)>>,
}

impl QsSheets<Detached> {
    /// The app from its default dir, logging to `<state dir>/sheets.log`.
    pub fn new(state_dir: &Path) -> Self {
        Self::with(
            Detached,
            SPEC.default_dir(),
            state_dir.join("sheets.log"),
            None,
        )
    }
}

impl<R: Runner> QsSheets<R> {
    /// `qs`: None finds one (see the module doc).
    pub fn with(runner: R, dir: PathBuf, log: PathBuf, qs: Option<PathBuf>) -> Self {
        Self {
            runner,
            dir,
            log,
            qs,
            last: Mutex::new(None),
        }
    }

    fn entry(&self) -> anyhow::Result<PathBuf> {
        let entry = SPEC.entry(&self.dir);
        std::fs::canonicalize(&entry).with_context(|| {
            format!(
                "no sheets app at {} (set {})",
                entry.display(),
                SPEC.shell_dir_env
            )
        })
    }
}

impl<R: Runner> SheetsApp for QsSheets<R> {
    fn start(&self) -> anyhow::Result<()> {
        let mut last = self.last.lock().unwrap();
        if last.is_some_and(|(t, pid)| t.elapsed() < CONNECT && self.runner.alive(pid)) {
            return Ok(());
        }
        let entry = self.entry()?;
        let qs = match &self.qs {
            Some(q) => q.clone(),
            None => spectra_qsapp::qs::qs_for(None, &entry),
        };
        let pid = self
            .runner
            .spawn(&qs, &entry, &self.log)
            .with_context(|| format!("starting {}", qs.display()))?;
        eprintln!("vault: sheets: started the sheets app (pid {pid})");
        *last = Some((Instant::now(), pid));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[derive(Default)]
    struct Fake {
        spawns: AtomicUsize,
        fail: bool,
        dead: std::sync::atomic::AtomicBool,
        seen: Mutex<Vec<(PathBuf, PathBuf, PathBuf)>>,
    }
    impl Runner for &Fake {
        fn spawn(&self, qs: &Path, entry: &Path, log: &Path) -> std::io::Result<u32> {
            self.spawns.fetch_add(1, Ordering::Relaxed);
            self.seen
                .lock()
                .unwrap()
                .push((qs.into(), entry.into(), log.into()));
            if self.fail {
                return Err(std::io::Error::other("no qs"));
            }
            Ok(42)
        }
        fn alive(&self, _pid: u32) -> bool {
            !self.dead.load(Ordering::Relaxed)
        }
    }

    fn shell_dir() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("vault-sheets.qml"), "").unwrap();
        t
    }

    #[test]
    fn starts_qs_with_the_entry_and_the_log_once_at_a_time() {
        let dir = shell_dir();
        let fake = Fake::default();
        let app = QsSheets::with(
            &fake,
            dir.path().into(),
            "/state/sheets.log".into(),
            Some("/bin/qs".into()),
        );
        app.start().unwrap();
        app.start().unwrap();
        assert_eq!(
            fake.spawns.load(Ordering::Relaxed),
            1,
            "one start at a time"
        );
        let (qs, entry, log) = fake.seen.lock().unwrap()[0].clone();
        assert_eq!(qs, PathBuf::from("/bin/qs"));
        assert_eq!(
            entry,
            std::fs::canonicalize(dir.path().join("vault-sheets.qml")).unwrap()
        );
        assert_eq!(log, PathBuf::from("/state/sheets.log"));
    }

    #[test]
    fn an_app_that_quit_is_started_again_at_once() {
        // It quits on its own after a typed secret; the next bubble must not wait out CONNECT.
        let dir = shell_dir();
        let fake = Fake::default();
        let app = QsSheets::with(&fake, dir.path().into(), "/l".into(), Some("/q".into()));
        app.start().unwrap();
        fake.dead.store(true, Ordering::Relaxed);
        app.start().unwrap();
        assert_eq!(fake.spawns.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn a_missing_app_or_a_failed_start_is_an_error_and_tried_again() {
        let empty = tempfile::tempdir().unwrap();
        let fake = Fake::default();
        let app = QsSheets::with(&fake, empty.path().into(), "/l".into(), Some("/q".into()));
        let e = format!("{:#}", app.start().unwrap_err());
        assert!(
            e.contains("vault-sheets.qml") && e.contains("SPECTRA_VAULT_SHELL"),
            "{e}"
        );
        assert_eq!(fake.spawns.load(Ordering::Relaxed), 0);

        let dir = shell_dir();
        let failing = Fake {
            fail: true,
            ..Default::default()
        };
        let app = QsSheets::with(&failing, dir.path().into(), "/l".into(), Some("/q".into()));
        assert!(app.start().is_err());
        assert!(
            app.start().is_err(),
            "a failed start does not block the next"
        );
        assert_eq!(failing.spawns.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn the_spec_finds_the_qml_in_the_repo_and_package_dirs() {
        assert!(SPEC.beside.contains(&"../share/spectra-vault/shell"));
        assert!(SPEC.beside.contains(&"../../shell"));
        // The repo's app is where the spec says. Needs the QML: nix/workspace.nix skips tests named `qml`.
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shell");
        assert!(SPEC.entry(&repo).is_file(), "{}", repo.display());
    }
}
