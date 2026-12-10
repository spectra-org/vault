//! `[session]` (AS1 of 173): the vault's part in the login session.

use serde::Deserialize;

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Session {
    /// Start the systemd user target `spectra-signed-in.target` on the
    /// first unlock of a session, so apps behind it (`WantedBy` it) start
    /// once you're signed in. Nothing happens without a systemd user manager.
    pub signed_in_target: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            signed_in_target: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::{Config, parse_vault_toml};

    #[test]
    fn on_by_default() {
        assert!(Config::default().session.signed_in_target);
        let c = parse_vault_toml("[session]\nsigned_in_target = false\n").unwrap();
        assert!(!c.session.signed_in_target);
        assert!(parse_vault_toml("[session]\ntarget = 1\n").is_err());
    }
}
