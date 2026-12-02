//! Starting the service (see `spectra_servicekit::launch`).

use std::path::{Path, PathBuf};

use crate::paths::{APP, Env};

pub use spectra_servicekit::launch::{Build, managed, own_dir, spawn_detached};

/// The systemd user unit the home-manager module makes for the service.
pub const UNIT: &str = APP.unit;

/// The service binary: `SPECTRA_VAULT`, else `spectra-vault` in `beside`
/// when it is there, else `spectra-vault` on PATH.
pub fn service_binary(env: Env, beside: Option<&Path>) -> PathBuf {
    APP.service_binary(env, beside)
}

/// The systemctl arguments when a unit owns the service, else `None`.
pub fn systemctl_args(env: Env, args: &[&str]) -> Option<Vec<&'static str>> {
    APP.systemctl_args(env, args)
}

/// Starts the service (`bin args…`): through systemd when a unit owns it
/// (a missing unit falls back), else detached with output appended to `log`.
pub fn start_service(env: Env, bin: &Path, args: &[&str], log: &Path) -> std::io::Result<()> {
    APP.start_service(env, bin, args, log)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn systemd_owns_the_service_only_when_managed() {
        let none = |_: &str| -> Option<OsString> { None };
        assert_eq!(systemctl_args(&none, &["serve"]), None);
        let spawn =
            |k: &str| -> Option<OsString> { (k == "SPECTRA_SERVICES").then(|| "spawn".into()) };
        assert_eq!(systemctl_args(&spawn, &["serve"]), None);
        let sd =
            |k: &str| -> Option<OsString> { (k == "SPECTRA_SERVICES").then(|| "systemd".into()) };
        assert_eq!(
            systemctl_args(&sd, &["serve"]),
            Some(vec![
                "--user",
                "--no-block",
                "start",
                "spectra-vault.service"
            ])
        );
    }

    #[test]
    fn unit_is_pinned() {
        assert_eq!(UNIT, "spectra-vault.service");
    }

    #[test]
    fn binary_from_env_then_beside_then_path() {
        let none = |_: &str| -> Option<OsString> { None };
        let t = tempfile::tempdir().unwrap();
        assert_eq!(
            service_binary(&none, Some(t.path())),
            PathBuf::from("spectra-vault")
        );
        std::fs::write(t.path().join("spectra-vault"), "").unwrap();
        assert_eq!(
            service_binary(&none, Some(t.path())),
            t.path().join("spectra-vault")
        );
        let set = |k: &str| -> Option<OsString> { (k == "SPECTRA_VAULT").then(|| "/x/sm".into()) };
        assert_eq!(service_binary(&set, Some(t.path())), PathBuf::from("/x/sm"));
    }
}
