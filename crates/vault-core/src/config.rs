//! The vault config (105): vault.toml at the top level, or the `[vault]`
//! table of Spectra's config.toml (see `file`). Accounts are app state (the
//! accounts kit, 106); `[[accounts]]` here only declares some (`accounts`).

use serde::Deserialize;

pub mod accounts;
mod autofill;
mod browser;
mod file;
mod fill;
mod passkeys;
mod window;

pub use autofill::{Autofill, Fallback, Match, Show, Suggest, Totp, Trigger};
pub use browser::Browser;
pub use file::{Source, load, parse_spectra_toml, parse_vault_toml, source};
pub use fill::Fill;
pub use passkeys::{Passkeys, Verify};
pub use window::{Close, Placement, Window};

/// How the SSH agent asks before a key signs.
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Confirm {
    /// Every signature (a card in the shell).
    #[default]
    Always,
    /// Once per key until the vault locks.
    Session,
    /// Never asks.
    Never,
}

/// What the vault shows while the screen is shared (010).
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum Privacy {
    /// Names only: no usernames, hosts or codes; Show refuses.
    #[default]
    Hidden,
    Shown,
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Clipboard {
    /// Seconds until a copied secret is cleared (if still ours); 0 never.
    #[schemars(range(max = 600))]
    pub clear_s: u32,
}

impl Default for Clipboard {
    fn default() -> Self {
        Self { clear_s: 30 }
    }
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Typing {
    /// Typing into the focused window at all (off by default).
    pub enable: bool,
    /// The wait before typing; the focused window must still be the one asked for.
    #[schemars(range(min = 100, max = 5000))]
    pub delay_ms: u32,
    /// Press Enter after the password ("type login").
    pub enter: bool,
}

impl Default for Typing {
    fn default() -> Self {
        Self {
            enable: false,
            delay_ms: 300,
            enter: false,
        }
    }
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Lock {
    /// Minutes without use until every account locks; 0 never.
    #[schemars(range(max = 1440))]
    pub idle_min: u32,
    /// Lock when Spectra's screen lock engages (the shell tells the service).
    pub on_screen_lock: bool,
    /// Lock before suspend and hibernate (logind).
    pub on_suspend: bool,
}

impl Default for Lock {
    fn default() -> Self {
        Self {
            idle_min: 15,
            on_screen_lock: true,
            on_suspend: true,
        }
    }
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Unlock {
    /// Keep each account's user key in the session keyring and unlock from it.
    pub keyring: bool,
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Ssh {
    /// The SSH agent (SSH_AUTH_SOCK is yours to point at it).
    pub enable: bool,
    /// When the agent asks before a key signs.
    pub confirm: Confirm,
    /// Where the question shows.
    pub ask: SshAsk,
}

impl Default for Ssh {
    fn default() -> Self {
        Self {
            enable: false,
            confirm: Confirm::Always,
            ask: SshAsk::Sheet,
        }
    }
}

/// Where the SSH agent asks.
#[derive(
    Deserialize, serde::Serialize, schemars::JsonSchema, Debug, Clone, Copy, PartialEq, Eq, Default,
)]
#[serde(rename_all = "lowercase")]
pub enum SshAsk {
    /// The vault's own sheet (the sheets app) on the focused monitor;
    /// "Allow for this session" lasts until the vault locks.
    #[default]
    Sheet,
    /// A card in Spectra's shell; "10 min" remembers a key that long.
    Shell,
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Modes {
    /// What the vault shows while the screen is shared.
    pub sharing: Privacy,
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Sync {
    /// Minutes between syncs while unlocked.
    #[schemars(range(min = 5, max = 1440))]
    pub refresh_min: u32,
}

impl Default for Sync {
    fn default() -> Self {
        Self { refresh_min: 30 }
    }
}

#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// The vault on (in vault.toml on unless set; the service keeps running
    /// while on).
    pub enable: bool,
    /// `[launcher]`: unknown: a config that has it gets a warning and the
    /// rest applies (094).
    #[schemars(skip)]
    pub launcher: Option<serde::de::IgnoredAny>,
    /// `[window]`: the Passwords app's window.
    pub window: Window,
    /// `[clipboard]`: copied secrets.
    pub clipboard: Clipboard,
    /// `[type]`: typing into the focused window.
    #[serde(rename = "type")]
    pub typing: Typing,
    /// `[lock]`: when the vault locks itself.
    pub lock: Lock,
    /// `[unlock]`: how it unlocks.
    pub unlock: Unlock,
    /// `[ssh]`: the SSH agent.
    pub ssh: Ssh,
    /// `[modes]`: what shows in modes (sharing).
    pub modes: Modes,
    /// `[sync]`: syncing with the server.
    pub sync: Sync,
    /// `[passkeys]`: passkeys through the FIDO helper.
    pub passkeys: Passkeys,
    /// `[autofill]`: the bubble at the focused login field.
    pub autofill: Autofill,
    /// `[fill]`: the Fill hotkey.
    pub fill: Fill,
    /// `[browser]`: the Spectra browser extension (Firefox, Zen).
    pub browser: Browser,
    /// Declared accounts: locked in the app, signed in there.
    pub accounts: Vec<accounts::AccountEntry>,
    /// The file sets `enable` (106 fix): without it, the installed app is on.
    #[serde(skip)]
    pub enable_set: bool,
}

impl Config {
    /// What the config still says but is left out (094's rule), one line each.
    pub fn warnings(&self) -> Vec<String> {
        let mut w = Vec::new();
        if self.launcher.is_some() {
            w.push(
                "vault: [launcher] is left out: the launcher's vault mode was removed (use the Passwords app)"
                    .to_string(),
            );
        }
        w
    }

    pub fn validate(&self) -> anyhow::Result<()> {
        if self.clipboard.clear_s > 600 {
            anyhow::bail!("vault: clipboard.clear_s must be 0-600");
        }
        if !(100..=5000).contains(&self.typing.delay_ms) {
            anyhow::bail!("vault: type.delay_ms must be 100-5000");
        }
        if self.lock.idle_min > 1440 {
            anyhow::bail!("vault: lock.idle_min must be 0-1440");
        }
        if !(5..=1440).contains(&self.sync.refresh_min) {
            anyhow::bail!("vault: sync.refresh_min must be 5-1440");
        }
        if self.autofill.code_s > 600 {
            anyhow::bail!("vault: autofill.code_s must be 0-600");
        }
        if self.autofill.suggest_after > 100 {
            anyhow::bail!("vault: autofill.suggest_after must be 0-100");
        }
        self.passkeys.validate()?;
        accounts::validate(&self.accounts)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_safe() {
        let c = Config::default();
        assert!(!c.enable);
        assert!(!c.typing.enable, "typing is off by default");
        assert!(!c.ssh.enable, "the agent is off by default");
        assert_eq!(c.ssh.confirm, Confirm::Always);
        assert_eq!(c.ssh.ask, SshAsk::Sheet, "SS1 by default");
        assert_eq!(c.modes.sharing, Privacy::Hidden);
        assert_eq!(c.clipboard.clear_s, 30);
        assert!(c.launcher.is_none() && c.warnings().is_empty());
        assert_eq!(c.window.close, Close::Hide);
        assert!(c.lock.on_screen_lock && c.lock.on_suspend);
        c.validate().unwrap();
    }

    #[test]
    fn keys_parse_and_bad_values_fail() {
        let c = parse_vault_toml(
            "[type]\nenable = true\ndelay_ms = 500\n[ssh]\nenable = true\nconfirm = \"session\"\n[launcher]\nprefix = \"#\"\n",
        )
        .unwrap();
        assert!(c.enable && c.typing.enable && c.ssh.enable);
        assert_eq!(c.typing.delay_ms, 500);
        assert_eq!(c.ssh.confirm, Confirm::Session);
        assert_eq!(
            parse_vault_toml("[ssh]\nask = \"shell\"\n")
                .unwrap()
                .ssh
                .ask,
            SshAsk::Shell
        );
        assert_eq!(c.warnings().len(), 1, "[launcher] is a warning now");
        for bad in [
            "[type]\ndelay_ms = 10\n",
            "[clipboard]\nclear_s = 9999\n",
            "[sync]\nrefresh_min = 1\n",
            "[ssh]\nconfirm = \"sometimes\"\n",
            "[ssh]\nask = \"popup\"\n",
            "[[accounts]]\nname = \"x\"\nserver = \"bitwarden.com\"\nemail = \"a@b\"\npassword_file = \"/run/pw\"\n",
        ] {
            assert!(parse_vault_toml(bad).is_err(), "{bad}");
        }
    }
}
