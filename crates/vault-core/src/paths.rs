//! Where the vault app keeps things (see `spectra_servicekit::paths`), plus
//! the vault's own sockets: the SSH agent and the qutebrowser bridge.

use std::path::PathBuf;

use spectra_servicekit::App;
use spectra_servicekit::env::set;
pub use spectra_servicekit::env::{Env, env};
use spectra_servicekit::paths::beside_spectra_socket;
pub use spectra_servicekit::paths::{config_dir, spectra_config};

pub const APP: App = App {
    name: "vault",
    bin: "spectra-vault",
    bin_env: "SPECTRA_VAULT",
    config_env: "SPECTRA_VAULT_CONFIG",
    unit: "spectra-vault.service",
};

/// The service's socket; `None` without `XDG_RUNTIME_DIR` (and no `SPECTRA_SOCKET`).
pub fn socket(env: Env) -> Option<PathBuf> {
    APP.socket(env)
}

/// The SSH agent's socket: `<SPECTRA_SOCKET>-vault-ssh`, else
/// `$XDG_RUNTIME_DIR/spectra-vault/ssh-agent.sock` (the path for `SSH_AUTH_SOCK`).
pub fn ssh_socket(env: Env) -> Option<PathBuf> {
    beside_spectra_socket(env, "-vault-ssh", "spectra-vault/ssh-agent.sock")
}

/// Where the qutebrowser bridge (`hooks/qutebrowser.py`) puts
/// the focused window's page origin, one file per qutebrowser pid:
/// `$XDG_RUNTIME_DIR/spectra-vault/qutebrowser`.
pub fn qutebrowser_pages(env: Env) -> Option<PathBuf> {
    set(env, "XDG_RUNTIME_DIR").map(|r| PathBuf::from(r).join("spectra-vault/qutebrowser"))
}

/// `$XDG_STATE_HOME/spectra/vault` (or `~/.local/state/…`).
pub fn state_dir(env: Env) -> Option<PathBuf> {
    APP.state_dir(env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::ffi::OsString;

    fn with(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let m: HashMap<String, OsString> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), OsString::from(v)))
            .collect();
        move |k| m.get(k).cloned()
    }

    #[test]
    fn socket_beside_spectra_socket_else_runtime() {
        assert_eq!(
            ssh_socket(&with(&[("XDG_RUNTIME_DIR", "/run/user/1")])),
            Some("/run/user/1/spectra-vault/ssh-agent.sock".into())
        );
        assert_eq!(
            ssh_socket(&with(&[("SPECTRA_SOCKET", "/tmp/x/s")])),
            Some("/tmp/x/s-vault-ssh".into())
        );
        let e = with(&[
            ("SPECTRA_SOCKET", "/tmp/x/s"),
            ("XDG_RUNTIME_DIR", "/run/user/1"),
        ]);
        assert_eq!(socket(&e), Some("/tmp/x/s-vault".into()));
        let e = with(&[("SPECTRA_SOCKET", ""), ("XDG_RUNTIME_DIR", "/run/user/1")]);
        assert_eq!(socket(&e), Some("/run/user/1/spectra-vault.sock".into()));
        assert_eq!(socket(&with(&[])), None);
    }

    #[test]
    fn runtime_paths_are_pinned() {
        let e = with(&[("XDG_RUNTIME_DIR", "/run/user/1"), ("HOME", "/h")]);
        assert_eq!(socket(&e), Some("/run/user/1/spectra-vault.sock".into()));
        assert_eq!(
            qutebrowser_pages(&e),
            Some("/run/user/1/spectra-vault/qutebrowser".into())
        );
        assert_eq!(config_dir(&e), Some("/h/.config/spectra".into()));
        let e = with(&[("SPECTRA_SOCKET", "/tmp/x/s"), ("XDG_RUNTIME_DIR", "")]);
        assert_eq!(qutebrowser_pages(&e), None);
        assert_eq!(ssh_socket(&with(&[])), None);
    }

    #[test]
    fn state_and_config_dirs() {
        let e = with(&[("HOME", "/h")]);
        assert_eq!(state_dir(&e), Some("/h/.local/state/spectra/vault".into()));
        assert_eq!(
            spectra_config(&e),
            Some("/h/.config/spectra/config.toml".into())
        );
        let e = with(&[
            ("HOME", "/h"),
            ("XDG_STATE_HOME", "/s"),
            ("XDG_CONFIG_HOME", "/c"),
            ("SPECTRA_CONFIG", "/t/c.toml"),
        ]);
        assert_eq!(state_dir(&e), Some("/s/spectra/vault".into()));
        assert_eq!(config_dir(&e), Some("/c/spectra".into()));
        assert_eq!(spectra_config(&e), Some("/t/c.toml".into()));
        assert_eq!(state_dir(&with(&[])), None);
    }
}
