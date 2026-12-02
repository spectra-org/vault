//! `[browser]` (115): what the vault does with the Spectra browser
//! extension (browser). Fills need no key here: a connected extension
//! gives the bubble its page and does the fill whenever it is there.

use serde::Deserialize;

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Browser {
    /// Offer "Save login?" / "Update password?" after a sign-in the
    /// extension saw (nothing is saved without your click).
    pub save: bool,
}

impl Default for Browser {
    fn default() -> Self {
        Self { save: true }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::{Config, parse_vault_toml};

    #[test]
    fn defaults_and_keys() {
        assert!(Config::default().browser.save);
        let c = parse_vault_toml("[browser]\nsave = false\n").unwrap();
        assert!(!c.browser.save);
        assert!(parse_vault_toml("[browser]\nfill = 1\n").is_err());
    }
}
