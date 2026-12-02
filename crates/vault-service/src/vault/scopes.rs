//! The vault's app rules (114): held with the accounts, written through
//! the account store (`scopes.json`).

use super::Vault;
use crate::scopes::Scopes;

impl Vault {
    pub fn scopes(&self) -> &Scopes {
        &self.scopes
    }

    /// Changes the app rules and writes them (only when they changed).
    pub fn change_scopes(&mut self, f: impl FnOnce(&mut Scopes)) -> anyhow::Result<()> {
        let before = self.scopes.clone();
        f(&mut self.scopes);
        if self.scopes == before {
            return Ok(());
        }
        self.store.set_scopes(&self.scopes.text())
    }
}
