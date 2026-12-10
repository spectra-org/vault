//! `[fill]` (105 phase "autofill"): the Fill hotkey (`spectra:vault_fill`)
//! asks which login to fill into the focused app (WL1) and types or copies
//! it. `atspi`: read the focused field (password or not) and a browser's
//! page host over the accessibility bus when the app exposes them.
//! `request`: an app's sign-in form may ask for the same sheet itself
//! (`fill_request`, VS1 of 173), only from the window classes listed.

use serde::Deserialize;

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Fill {
    /// The Fill hotkey (`spectra:vault_fill`).
    pub enable: bool,
    /// Ask the accessibility bus (AT-SPI) about the focused field.
    pub atspi: bool,
    /// Apps' "Fill from vault" buttons (`fill_request`): the vault's sheet
    /// opens for the app's server and types user name, Tab, password into
    /// the app's window once you confirm (also with `[type] enable` off).
    pub request: bool,
    /// The window classes whose apps may ask (any case); one ending in `*`
    /// is a prefix. `spectra-*`: each Spectra app's own class (its
    /// `//@ pragma AppId`, e.g. `spectra-calendar`); `spectra`: the shell's
    /// windows. The asker must also be the focused window's process, and
    /// you confirm in the sheet.
    pub request_classes: Vec<String>,
}

impl Default for Fill {
    fn default() -> Self {
        Self {
            enable: true,
            atspi: true,
            request: true,
            request_classes: vec!["spectra".into(), "spectra-*".into()],
        }
    }
}

impl Fill {
    /// Whether an app of window class `class` may send `fill_request`.
    pub fn request_from(&self, class: &str) -> bool {
        self.request
            && !class.is_empty()
            && self.request_classes.iter().any(|c| class_matches(c, class))
    }
}

/// `pattern` is `class` in any case, or ends in `*` and `class` starts
/// with the rest.
fn class_matches(pattern: &str, class: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(prefix) => class
            .get(..prefix.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(prefix)),
        None => pattern.eq_ignore_ascii_case(class),
    }
}

#[cfg(test)]
mod tests {
    use crate::config::{Config, parse_vault_toml};

    #[test]
    fn defaults_and_keys() {
        let c = Config::default();
        assert!(c.fill.enable && c.fill.atspi && c.fill.request);
        for ok in [
            "spectra-calendar",
            "Spectra-Music",
            "spectra-files-pick",
            "spectra",
        ] {
            assert!(c.fill.request_from(ok), "{ok}");
        }
        for no in ["org.quickshell", "firefox", "spectral", "my-spectra-x", ""] {
            assert!(!c.fill.request_from(no), "{no}");
        }
        let c = parse_vault_toml("[fill]\nenable = false\natspi = false\n").unwrap();
        assert!(!c.fill.enable && !c.fill.atspi);
        assert!(parse_vault_toml("[fill]\nhotkey = 1\n").is_err());
        let c = parse_vault_toml("[fill]\nrequest = false\n").unwrap();
        assert!(!c.fill.request_from("spectra-calendar"));
        let c = parse_vault_toml("[fill]\nrequest_classes = [\"kitty\"]\n").unwrap();
        assert!(c.fill.request_from("kitty") && !c.fill.request_from("spectra-calendar"));
        assert!(!c.fill.request_from("kitty2"));
        let c = parse_vault_toml("[fill]\nrequest_classes = [\"org.my*\"]\n").unwrap();
        assert!(c.fill.request_from("org.MyApp") && !c.fill.request_from("org.m"));
    }
}
