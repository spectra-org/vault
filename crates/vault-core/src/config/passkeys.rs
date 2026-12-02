//! `[passkeys]` (105 phase 3): the vault's passkeys as a virtual FIDO2
//! key, through the spectra-fido-helper system service.

use serde::Deserialize;

/// How a passkey request verifies the user.
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Verify {
    /// An unlocked vault and Continue in the sheet count (like Bitwarden's
    /// browser extension).
    #[default]
    Unlock,
    /// The PIN or master password in the sheet, every time.
    Always,
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Passkeys {
    /// Serve the vault's passkeys (off by default; needs the helper).
    pub enable: bool,
    /// How a passkey request verifies the user.
    pub verify: Verify,
    /// The helper's socket.
    pub socket: String,
    /// Log one line per passkey request to the service log: RP id, how many
    /// credentials the RP allowed, the chosen credential's id prefix and
    /// account, the flags and counter sent, whether a user handle went out.
    /// Never keys, user handles, names or e-mail addresses. Also
    /// `SPECTRA_VAULT_DEBUG=1`.
    pub debug: bool,
}

pub const DEFAULT_SOCKET: &str = "/run/spectra-fido/helper.sock";

impl Default for Passkeys {
    fn default() -> Self {
        Self {
            enable: false,
            verify: Verify::Unlock,
            socket: DEFAULT_SOCKET.into(),
            debug: false,
        }
    }
}

impl Passkeys {
    pub fn validate(&self) -> anyhow::Result<()> {
        if !self.socket.starts_with('/') {
            anyhow::bail!("vault: passkeys.socket must be an absolute path");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, parse_spectra_toml, parse_vault_toml};

    #[test]
    fn defaults_are_off() {
        let c = Config::default();
        assert!(!c.passkeys.enable, "passkeys are off by default");
        assert!(!c.passkeys.debug);
        assert_eq!(c.passkeys.verify, Verify::Unlock);
        assert_eq!(c.passkeys.socket, DEFAULT_SOCKET);
    }

    #[test]
    fn keys_parse_and_bad_values_fail() {
        let c = parse_vault_toml(
            "[passkeys]\nenable = true\nverify = \"always\"\nsocket = \"/tmp/h.sock\"\ndebug = true\n",
        )
        .unwrap();
        assert!(c.passkeys.enable);
        assert_eq!(c.passkeys.verify, Verify::Always);
        assert_eq!(c.passkeys.socket, "/tmp/h.sock");
        assert!(c.passkeys.debug);
        let c = parse_spectra_toml("[vault.passkeys]\nenable = true\n").unwrap();
        assert!(c.passkeys.enable && c.passkeys.verify == Verify::Unlock);
        for bad in [
            "[passkeys]\nverify = \"never\"\n",
            "[passkeys]\nsocket = \"rel.sock\"\n",
            "[passkeys]\npin = 1\n",
        ] {
            assert!(parse_vault_toml(bad).is_err(), "{bad}");
        }
    }
}
