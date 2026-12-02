//! The provider port (105): a password-manager backend (Bitwarden and
//! Vaultwarden first, `crate::bitwarden`). Blocking: the service runs it on
//! the blocking pool. What a provider keeps per account is an
//! `AccountRecord` (app state, `crate::accounts`): nothing in it opens the
//! vault without the master password, the PIN or the keyring.

use serde::{Deserialize, Serialize};

use super::item::Item;
use crate::secret::Secret;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Kdf {
    /// 0 PBKDF2-SHA256, 1 Argon2id.
    pub kind: u8,
    pub iterations: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parallelism: Option<u32>,
}

/// One account's app state (vault/accounts.json). Encrypted fields are the
/// provider's own format (Bitwarden EncStrings).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct AccountRecord {
    pub name: String,
    pub server: String,
    pub email: String,
    pub kdf: Kdf,
    pub device_id: String,
    /// The user key wrapped by the master key.
    pub user_key: String,
    /// The private key wrapped by the user key (organisations, SSH).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_key: Option<String>,
    /// The refresh token wrapped by the user key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<String>,
    /// The user key wrapped by a key from the PIN (none: no PIN).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    /// Unix seconds of the last good sync.
    #[serde(default)]
    pub synced: u64,
}

/// A second factor the server asked for (Bitwarden's numbers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Factor {
    Authenticator,
    Email,
    Yubikey,
    Other(u8),
}

impl Factor {
    pub fn from_code(c: u8) -> Self {
        match c {
            0 => Self::Authenticator,
            1 => Self::Email,
            3 => Self::Yubikey,
            o => Self::Other(o),
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Self::Authenticator => 0,
            Self::Email => 1,
            Self::Yubikey => 3,
            Self::Other(o) => o,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Authenticator => "authenticator app",
            Self::Email => "email code",
            Self::Yubikey => "YubiKey OTP",
            Self::Other(_) => "unsupported method",
        }
    }
}

pub struct LoginRequest {
    pub name: String,
    pub server: String,
    pub email: String,
    pub password: Secret,
    pub device_id: String,
    /// The second factor and its code.
    pub factor: Option<(Factor, String)>,
    /// The new-device code bitwarden.com emails.
    pub device_otp: Option<String>,
}

pub enum LoginOutcome {
    Done(Box<AccountRecord>, Box<dyn Session>),
    /// Ask for one of these and log in again with `factor`.
    SecondFactor(Vec<Factor>),
    /// Ask for the emailed new-device code and log in again with `device_otp`.
    DeviceOtp,
}

/// How an unlock proves itself.
pub enum Proof<'a> {
    Password(&'a Secret),
    Pin(&'a Secret),
    /// The user key itself (from the keyring).
    UserKey(&'a Secret),
}

pub trait VaultProvider: Send + Sync {
    fn login(&self, req: &LoginRequest) -> anyhow::Result<LoginOutcome>;
    /// Asks the server to email a login code (2FA by email).
    fn send_email_code(&self, req: &LoginRequest) -> anyhow::Result<()>;
    /// Opens the keys from the record (no network). A wrong proof is an error
    /// that says so.
    fn unlock(&self, rec: &AccountRecord, proof: Proof) -> anyhow::Result<Box<dyn Session>>;
}

/// An unlocked account's keys (in memory until dropped).
pub trait Session: Send {
    /// Decrypts a cached sync into items (no network).
    fn items(&self, cache: &str) -> anyhow::Result<Vec<Item>>;
    /// Fetches a new sync; returns it to cache (still encrypted). May renew
    /// the refresh token in `rec`.
    fn sync(&mut self, rec: &mut AccountRecord) -> anyhow::Result<String>;
    /// The user key, for the keyring.
    fn user_key(&self) -> Secret;
    /// The user key wrapped for this PIN (stored as `rec.pin`).
    fn wrap_pin(&self, rec: &AccountRecord, pin: &Secret) -> anyhow::Result<String>;
    /// Writes a passkey to the server (105 phase 3): onto `w.item`, or a
    /// new login. `cache` is the account's cached sync (the item's current
    /// encrypted form). The caller syncs afterwards.
    fn save_passkey(
        &mut self,
        _rec: &mut AccountRecord,
        _cache: &str,
        _w: &super::passkey::PasskeyWrite,
    ) -> anyhow::Result<()> {
        anyhow::bail!("this provider cannot save passkeys")
    }
    /// The folders and collections of a cached sync.
    fn groups(&self, _cache: &str) -> Vec<super::library::GroupRaw> {
        Vec::new()
    }
    /// Changes an item on the server (the Passwords app);
    /// returns the item's id (a new one's too). The caller syncs afterwards.
    fn write(
        &mut self,
        _rec: &mut AccountRecord,
        _cache: &str,
        _w: &super::write::ItemWrite,
    ) -> anyhow::Result<String> {
        anyhow::bail!("this provider cannot change items")
    }
}
