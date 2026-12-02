//! `[autofill]`: the vault follows the keyboard focus
//! over the accessibility bus (AT-SPI) and, on a login field of a window
//! it has logins for, shows the bubble under that field (the sheets app).
//! A click fills (typed into that window after a focus re-check); the
//! global `spectra:passwords_fill` opens it with the keyboard.

use serde::Deserialize;

/// When the bubble shows.
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    /// On every login field that gets the focus.
    #[default]
    Focus,
    /// Only on `spectra:passwords_fill` (the key).
    Key,
}

/// What starts autofill.
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Trigger {
    /// The vault follows the keyboard focus on the accessibility bus and
    /// offers logins at a login field (the bubble).
    #[default]
    Focus,
    /// Nothing is watched: the focused field is asked for only when
    /// `spectra:passwords_fill` is pressed (the picker then).
    Key,
}

/// The item's code after a fill (its login has a TOTP).
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Totp {
    /// Copied right after the fill (for a code page the vault does not
    /// see) and typed into the next code field of the same page by itself.
    #[default]
    Auto,
    /// Offered in the bubble on the next code field.
    Bubble,
    /// Copied right after the login is filled (as Bitwarden does).
    Clipboard,
    /// Not offered.
    Off,
}

/// Where the learned "Only <account> there?" shows (114).
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Suggest {
    /// A banner on the account's page in the Passwords app.
    #[default]
    App,
    /// A line in the next autofill bubble in that app, once.
    Bubble,
}

/// The fill key on a window with no login field and no login for it.
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Fallback {
    /// Nothing visible.
    #[default]
    None,
    /// A short "No login field here" and nothing else.
    Hint,
    /// The "Fill a login in <app>" picker over every login (WL1).
    Picker,
    /// The Passwords app, its search focused.
    Passwords,
}

/// How a login's URI matches the page (Bitwarden's match detection).
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum Match {
    /// The same site (base domain): every `*.example.org` login.
    Domain,
    /// The same host (`auth.example.org`); another port or path ranks lower.
    #[default]
    Host,
    /// The page's address starts with the URI.
    StartsWith,
    /// The page's address is the URI.
    Exact,
    /// The URI is a regular expression for the page's address.
    Regex,
    /// Never offered.
    Never,
}

impl Match {
    /// Bitwarden's number for a URI's own rule (`login.uris[].match`).
    pub fn from_bitwarden(n: u8) -> Option<Self> {
        Some(match n {
            0 => Self::Domain,
            1 => Self::Host,
            2 => Self::StartsWith,
            3 => Self::Exact,
            4 => Self::Regex,
            5 => Self::Never,
            _ => return None,
        })
    }
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Autofill {
    /// Autofill at the focused field. Off by default: it needs the
    /// session's accessibility on (every app then exposes its fields).
    /// Off, nothing of it runs: no accessibility listener, the switch is
    /// never turned on, no bubble.
    pub enable: bool,
    /// What starts it: the focus (`focus`, the bubble) or only the fill
    /// key (`key`: no listener at all).
    pub trigger: Trigger,
    /// When the bubble shows.
    pub show: Show,
    /// Turn the session's accessibility on (`org.a11y.Status IsEnabled`)
    /// while autofill is on, so apps expose their fields without a screen
    /// reader; set back when autofill is turned off. Apps read it at their
    /// start.
    pub accessibility: bool,
    /// After a fill, offer the item's code on the next short field of the
    /// same window for this long (seconds; 0: never).
    #[schemars(range(max = 600))]
    pub code_s: u32,
    /// How a login's URI matches the page when the URI has no rule of its
    /// own (Bitwarden's "default"). `host`, not Bitwarden's `domain`, so
    /// one site's many subdomains don't all match each other.
    #[serde(rename = "match")]
    pub default_match: Match,
    /// The key shown on the bubble's first row. Unset: the key bound to
    /// `spectra:passwords_fill`, read from Hyprland (a Lua bind needs
    /// `description = "spectra:passwords_fill"` in its options). A value
    /// (e.g. "SUPER SHIFT P") overrides it; "" shows none.
    pub hint_key: Option<String>,
    /// Press Enter after the password is filled.
    pub submit: bool,
    /// The item's code after a fill: typed into the next code field by
    /// itself (`auto`), offered there in the bubble, copied, or not at all.
    pub totp: Totp,
    /// After this many fills from one account in an app (and none from
    /// another there), suggest "Only <account> there?" (114). 0: never.
    #[schemars(range(max = 100))]
    pub suggest_after: u32,
    /// Where that suggestion shows: a banner on the account's page in the
    /// Passwords app until answered (`app`), or once as a line in the next
    /// bubble in that app (`bubble`).
    pub suggest: Suggest,
    /// The fill key where the focused window has no login field and no
    /// login of its own: nothing, a short hint, the picker over every
    /// login, or the Passwords app with its search.
    pub fallback: Fallback,
    /// A login field with no login for its page or app still gets the
    /// bubble with "Other logins…" (the search over every login this app
    /// may see, a pick for another site asked first), and the fill key
    /// there opens that search. False: no bubble without a match.
    pub others: bool,
}

impl Default for Autofill {
    fn default() -> Self {
        Self {
            enable: false,
            trigger: Trigger::Focus,
            show: Show::Focus,
            accessibility: true,
            code_s: 120,
            default_match: Match::Host,
            hint_key: None,
            submit: false,
            totp: Totp::Auto,
            suggest_after: 3,
            suggest: Suggest::App,
            fallback: Fallback::None,
            others: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse_vault_toml;

    #[test]
    fn defaults_and_keys() {
        let c = Autofill::default();
        assert!(!c.enable, "opt-in");
        assert!(c.others, "Other logins… without a match");
        assert!(
            !parse_vault_toml("[autofill]\nothers = false\n")
                .unwrap()
                .autofill
                .others
        );
        assert!(c.accessibility && c.show == Show::Focus && c.trigger == Trigger::Focus);
        let c = parse_vault_toml(
            "[autofill]\nenable = true\ntrigger = \"key\"\nshow = \"key\"\ncode_s = 0\n",
        )
        .unwrap()
        .autofill;
        assert!(c.enable && c.trigger == Trigger::Key && c.show == Show::Key && c.code_s == 0);
        assert!(parse_vault_toml("[autofill]\ntrigger = \"hover\"\n").is_err());
        assert!(parse_vault_toml("[autofill]\nshow = \"always\"\n").is_err());
        assert!(parse_vault_toml("[autofill]\ncode_s = 9999\n").is_err());
        assert_eq!(c.default_match, Match::Host);
        assert_eq!(c.hint_key, None, "read from Hyprland");
        let c =
            parse_vault_toml("[autofill]\nmatch = \"starts_with\"\nhint_key = \"SUPER SHIFT P\"\n")
                .unwrap()
                .autofill;
        assert_eq!(
            (c.default_match, c.hint_key.as_deref()),
            (Match::StartsWith, Some("SUPER SHIFT P"))
        );
        assert!(parse_vault_toml("[autofill]\nmatch = \"fuzzy\"\n").is_err());
        assert!(!c.submit && c.totp == Totp::Auto);
        let c = parse_vault_toml("[autofill]\nsubmit = true\ntotp = \"clipboard\"\n")
            .unwrap()
            .autofill;
        assert!(c.submit && c.totp == Totp::Clipboard);
        assert!(parse_vault_toml("[autofill]\ntotp = \"always\"\n").is_err());
        assert_eq!(c.suggest_after, 3);
        assert!(parse_vault_toml("[autofill]\nsuggest_after = 101\n").is_err());
        let c = parse_vault_toml("[autofill]\nsuggest_after = 0\n")
            .unwrap()
            .autofill;
        assert_eq!(c.suggest_after, 0);
        assert_eq!(c.fallback, Fallback::None);
        assert_eq!(c.suggest, Suggest::App);
        let c = parse_vault_toml("[autofill]\nsuggest = \"bubble\"\n")
            .unwrap()
            .autofill;
        assert_eq!(c.suggest, Suggest::Bubble);
        let c = parse_vault_toml("[autofill]\nfallback = \"passwords\"\n")
            .unwrap()
            .autofill;
        assert_eq!(c.fallback, Fallback::Passwords);
        let c = parse_vault_toml("[autofill]\nfallback = \"hint\"\n")
            .unwrap()
            .autofill;
        assert_eq!(c.fallback, Fallback::Hint);
        assert!(parse_vault_toml("[autofill]\nfallback = \"menu\"\n").is_err());
        assert_eq!(Match::from_bitwarden(0), Some(Match::Domain));
        assert_eq!(Match::from_bitwarden(5), Some(Match::Never));
        assert_eq!(Match::from_bitwarden(6), None);
    }
}
