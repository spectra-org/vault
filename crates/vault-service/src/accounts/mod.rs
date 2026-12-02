//! Where accounts live (105, 106): app state, on the shared accounts kit.
//! Port `AccountStore`, two parts:
//! - the kit's `accounts.json` (`roster`): the accounts added in the app,
//!   their fields only (kind `bitwarden`, `url`, `email`), merged with the
//!   ones vault.toml declares (`roster::Roster`);
//! - the vault's own per account, `<name>/keys.json` (`load`/`save`: the
//!   master-key-wrapped user key, KDF, private key, refresh token and PIN
//!   wrap, device id, last sync; nothing in it opens the vault without the
//!   master password, the PIN or the keyring) beside `<name>/sync.json`
//!   (the server's sync reply, still encrypted).
//!
//! Adapters: `JsonStore` (0600 files in 0700 dirs; moves a 105
//! accounts.json over once, `migrate`), `MemStore` (tests). Sign-ins run
//! behind the kit's `LoginFlow` (`flow`); server checks behind its
//! `ConnectionTest` (`crate::bitwarden::check`).

use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use spectra_accounts::Store as Roster;

use crate::vault::provider::AccountRecord;

pub mod flow;
mod json;
mod mem;
pub mod migrate;
pub mod roster;

pub use json::JsonStore;
pub use mem::MemStore;
pub use spectra_vault_core::config::accounts::valid_name;

pub trait AccountStore: Send + Sync {
    /// The kit's accounts file: the accounts added in the app.
    fn roster(&self) -> anyhow::Result<Roster>;
    fn set_roster(&self, s: &Roster) -> anyhow::Result<()>;
    /// Every signed-in account's keys.
    fn load(&self) -> anyhow::Result<Vec<AccountRecord>>;
    /// Writes these accounts' keys.
    fn save(&self, recs: &[AccountRecord]) -> anyhow::Result<()>;
    fn cache(&self, name: &str) -> anyhow::Result<Option<String>>;
    fn set_cache(&self, name: &str, text: &str) -> anyhow::Result<()>;
    /// Forgets an account's keys and cache (signed out).
    fn remove(&self, name: &str) -> anyhow::Result<()>;
    /// The app rules (114, `scopes.json`); None: none yet.
    fn scopes(&self) -> anyhow::Result<Option<String>> {
        Ok(None)
    }
    fn set_scopes(&self, _text: &str) -> anyhow::Result<()> {
        Ok(())
    }
}

/// Holds `<dir>/service.lock` while the service runs; an error when another
/// service has it (two services on one state dir would overwrite each
/// other's files, e.g. drop a PIN set through the other).
pub fn lock_dir(dir: &Path) -> anyhow::Result<std::fs::File> {
    std::fs::create_dir_all(dir)?;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(dir.join("service.lock"))?;
    for _ in 0..30 {
        if rustix::fs::flock(&f, rustix::fs::FlockOperation::NonBlockingLockExclusive).is_ok() {
            return Ok(f);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    anyhow::bail!(
        "another vault service uses {} (on another socket?): stop that one first",
        dir.display()
    )
}
