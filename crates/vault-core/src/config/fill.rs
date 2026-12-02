//! `[fill]` (105 phase "autofill"): the Fill hotkey (`spectra:vault_fill`)
//! asks which login to fill into the focused app (WL1) and types or copies
//! it. `atspi`: read the focused field (password or not) and a browser's
//! page host over the accessibility bus when the app exposes them.

use serde::Deserialize;

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Fill {
    /// The Fill hotkey (`spectra:vault_fill`).
    pub enable: bool,
    /// Ask the accessibility bus (AT-SPI) about the focused field.
    pub atspi: bool,
}

impl Default for Fill {
    fn default() -> Self {
        Self {
            enable: true,
            atspi: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::config::{Config, parse_vault_toml};

    #[test]
    fn defaults_and_keys() {
        let c = Config::default();
        assert!(c.fill.enable && c.fill.atspi);
        let c = parse_vault_toml("[fill]\nenable = false\natspi = false\n").unwrap();
        assert!(!c.fill.enable && !c.fill.atspi);
        assert!(parse_vault_toml("[fill]\nhotkey = 1\n").is_err());
    }
}
