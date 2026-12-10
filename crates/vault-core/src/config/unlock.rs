//! `[unlock]`: how an account opens besides its master password or PIN.

use serde::Deserialize;

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Unlock {
    /// Keep each account's user key in the session keyring and unlock from it.
    pub keyring: bool,
    /// `[unlock.fingerprint]`: a finger on the reader (fprintd) unlocks.
    pub fingerprint: Fingerprint,
}

/// A finger unlocks an account that was opened with its master password or
/// PIN since the service started: the service keeps that account's user key
/// in its memory (locked in RAM, never in a file) and asks fprintd itself.
/// Off by default: a key held while the vault is locked is a weaker
/// guarantee than the master password (decision 171).
#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Fingerprint {
    /// A finger unlocks (also in the autofill bubble) and verifies passkey sign-ins and saves with `[passkeys] verify = "always"`.
    pub enable: bool,
    /// Hours a held key lasts after the unlock that kept it (suspended time counts).
    #[schemars(range(min = 1, max = 168))]
    pub max_age_h: u32,
    /// Forget the held keys before every suspend too, not only before a
    /// hibernate (a machine that can hibernate always forgets them: logind
    /// does not say which sleep comes).
    pub forget_on_suspend: bool,
}

impl Default for Fingerprint {
    fn default() -> Self {
        Self {
            enable: false,
            max_age_h: 24,
            forget_on_suspend: false,
        }
    }
}

impl Fingerprint {
    pub fn validate(&self) -> anyhow::Result<()> {
        if !(1..=168).contains(&self.max_age_h) {
            anyhow::bail!("vault: unlock.fingerprint.max_age_h must be 1-168");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, parse_spectra_toml, parse_vault_toml};

    #[test]
    fn fingerprint_is_off_by_default() {
        let c = Config::default();
        assert!(!c.unlock.fingerprint.enable, "opt-in: a security trade-off");
        assert_eq!(c.unlock.fingerprint.max_age_h, 24);
        assert!(!c.unlock.fingerprint.forget_on_suspend);
    }

    #[test]
    fn keys_parse_and_bad_values_fail() {
        let c = parse_vault_toml(
            "[unlock]\nkeyring = true\n[unlock.fingerprint]\nenable = true\nmax_age_h = 8\nforget_on_suspend = true\n",
        )
        .unwrap();
        assert!(c.unlock.keyring);
        assert_eq!(
            c.unlock.fingerprint,
            Fingerprint {
                enable: true,
                max_age_h: 8,
                forget_on_suspend: true
            }
        );
        let c = parse_spectra_toml("[vault.unlock.fingerprint]\nenable = true\n").unwrap();
        assert!(c.unlock.fingerprint.enable && c.unlock.fingerprint.max_age_h == 24);
        for bad in [
            "[unlock.fingerprint]\nmax_age_h = 0\n",
            "[unlock.fingerprint]\nmax_age_h = 169\n",
            "[unlock.fingerprint]\ntries = 5\n",
            "[unlock]\nfingerprint = true\n",
        ] {
            assert!(parse_vault_toml(bad).is_err(), "{bad}");
        }
    }
}
