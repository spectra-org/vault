//! The vault's wire types (105): what the service tells its clients. No
//! secret is ever in here except `ServerMsg::Revealed` (an explicit Show)
//! and a TOTP code (short-lived, generated on request).

use serde::{Deserialize, Serialize};

/// One account's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Keys are in memory: items can be listed and used.
    Unlocked,
    /// Known, cache on disk, keys not in memory.
    #[default]
    Locked,
}

/// An account as the clients see it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct AccountInfo {
    /// Its name (unique; the `<account>` in item ids).
    pub name: String,
    /// The login email (empty while sharing with privacy hidden).
    pub email: String,
    /// The server's host, e.g. `vault.example.org`.
    pub server: String,
    pub status: Status,
    /// Items in its vault (0 while locked and never synced).
    pub items: usize,
    /// A PIN is set: the launcher offers it.
    pub pin: bool,
    /// The last sync, unix seconds; 0 never.
    pub synced: u64,
    /// The last sync or unlock problem, short and secret-free.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The accounts kit's part (106, `spectra_accounts::wire::AccountView`):
    /// `bitwarden`; the server's address (empty while private); `config`
    /// (locked, `managed_by` "vault.toml") or `app`; `ok` or `needed`
    /// ("Sign in needed": never signed in here, or signed out); `password`.
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub locked: Vec<String>,
    #[serde(default)]
    pub managed_by: String,
    #[serde(default)]
    pub login: String,
    #[serde(default)]
    pub auth: String,
    /// Unlocks from the keyring (`[vault.unlock] keyring` and signed in).
    #[serde(default)]
    pub keyring: bool,
    /// Which apps autofill offers its logins in (114).
    #[serde(default)]
    pub apps: AppScope,
}

/// Which apps an account's logins are offered in (114): its rule as
/// switches over every known app (classes only).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppScope {
    /// Apps not in the list get it (no rule, or an `except` rule).
    pub others: bool,
    pub apps: Vec<AppUse>,
    /// Apps where this account alone was filled into often: the page asks
    /// "Use only <account> there?" (`[autofill] suggest = "app"`).
    #[serde(default)]
    pub suggest: Vec<String>,
}

impl Default for AppScope {
    fn default() -> Self {
        Self {
            others: true,
            apps: Vec::new(),
            suggest: Vec::new(),
        }
    }
}

/// One known app (a window class) on an account's page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AppUse {
    pub class: String,
    /// This account's logins are offered there.
    pub on: bool,
    /// Fills from this account there so far.
    pub fills: u32,
}

/// The whole vault state, on connect and on every change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct VaultInfo {
    pub enable: bool,
    pub accounts: Vec<AccountInfo>,
    /// Bumped whenever the open accounts' items change (unlock, lock,
    /// sync, an edit): the Passwords app asks for its list again.
    #[serde(default)]
    pub revision: u64,
    /// The Passwords app's window (`[window]`).
    #[serde(default)]
    pub window: WindowInfo,
    /// Autofill is on (`[autofill] enable`): the sheets app stays for the
    /// bubble instead of quitting when idle.
    #[serde(default)]
    pub autofill: bool,
    /// Typing is allowed (`[vault.type] enable`).
    pub typing: bool,
    /// The screen is shared and privacy hides usernames, hosts and codes.
    pub private: bool,
    /// The SSH agent runs.
    pub ssh: bool,
    /// Seconds a copied secret stays (0: until replaced).
    pub clear_s: u32,
    /// `[vault.unlock] keyring`: an unlock without a secret tries the keyring.
    pub keyring: bool,
    /// The running sign-in (106; the kit's shape): steps, never a secret.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signin: Option<crate::accounts::VaultSignIn>,
    /// The last connection test (106).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<crate::accounts::VaultCheck>,
}

/// The Passwords app's window settings (`[vault.window]`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    /// "float" | "tile" | "rules" (as music and calendar).
    pub window: String,
    /// "hide" | "quit".
    pub close: String,
    /// "auto" | "app" | "system" | "none" (the title bar and buttons).
    #[serde(default = "auto")]
    pub decorations: String,
}

fn auto() -> String {
    "auto".into()
}

impl Default for WindowInfo {
    fn default() -> Self {
        Self {
            window: "float".into(),
            close: "hide".into(),
            decorations: auto(),
        }
    }
}

impl VaultInfo {
    pub fn any_unlocked(&self) -> bool {
        self.accounts.iter().any(|a| a.status == Status::Unlocked)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    #[default]
    Login,
    Note,
    Card,
    Identity,
    SshKey,
}

/// What can be copied, typed or revealed of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Password,
    Username,
    Totp,
    /// Username, Tab, password (and Enter with `[vault.type] enter`).
    Login,
    Notes,
    CardNumber,
    CardCode,
    /// The authenticator key itself (`otpauth://…` or base32), for the
    /// Passwords app's editor.
    TotpKey,
    /// An SSH key's public key (`ssh-ed25519 AAAA… comment`).
    PublicKey,
}

/// A TOTP code as shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Code {
    pub code: String,
    pub period: u32,
    /// Seconds until it changes.
    pub left: u32,
}

/// A row of the launcher's vault mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct ItemRow {
    /// `<account>:<item id>`.
    pub id: String,
    pub account: String,
    pub name: String,
    pub kind: ItemKind,
    /// The username (logins), brand and last digits (cards), the key type
    /// (SSH keys); empty while private.
    pub subtitle: String,
    /// The first URI's host; empty while private.
    pub host: String,
    pub has_password: bool,
    pub has_username: bool,
    pub has_totp: bool,
    /// Matched the window the search came from.
    pub matched: bool,
    pub favorite: bool,
}

/// An item shown with Ctrl+O: everything but the secrets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct ItemDetail {
    pub row: ItemRow,
    pub username: String,
    pub uris: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<Code>,
    /// The SSH key's fingerprint (`SHA256:…`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fingerprint: String,
    pub has_notes: bool,
    /// The Passwords app's detail; empty while private.
    #[serde(default)]
    pub links: Vec<crate::library::Link>,
    #[serde(default)]
    pub passkeys: Vec<crate::library::PasskeyFact>,
    /// The folder's name ("" none) and the collections' names.
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub folder_id: String,
    #[serde(default)]
    pub collections: Vec<String>,
    /// Earlier passwords kept (the entries come with `history`).
    #[serde(default)]
    pub history: u32,
    /// RFC 3339: the password's last change, the item's creation, last
    /// change, deletion ("" none).
    #[serde(default)]
    pub password_changed: String,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub revised: String,
    #[serde(default)]
    pub deleted: String,
    #[serde(default)]
    pub weak: bool,
    #[serde(default)]
    pub reused: bool,
    /// The account may change it (Bitwarden's `edit`; read-only collections).
    #[serde(default)]
    pub editable: bool,
    /// The server the account is on (the footer line).
    #[serde(default)]
    pub server: String,
}
