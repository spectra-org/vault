//! In memory, for tests.

use std::collections::HashMap;
use std::sync::Mutex;

use spectra_accounts::store::Stored;
use spectra_accounts::{Fields, Store as Roster};

use super::AccountStore;
use crate::vault::provider::AccountRecord;

#[derive(Default)]
pub struct MemStore {
    pub roster: Mutex<Roster>,
    pub recs: Mutex<Vec<AccountRecord>>,
    pub caches: Mutex<HashMap<String, String>>,
}

impl MemStore {
    /// A signed-in app account: its fields in the roster, its keys.
    pub fn put(&self, rec: AccountRecord) {
        let mut fields = Fields::new();
        fields.insert("url".into(), rec.server.clone().into());
        fields.insert("email".into(), rec.email.clone().into());
        let _ = self.roster.lock().unwrap().add(Stored {
            name: rec.name.clone(),
            kind: "bitwarden".into(),
            adopted: false,
            fields,
        });
        self.recs.lock().unwrap().push(rec);
    }
}

impl AccountStore for MemStore {
    fn roster(&self) -> anyhow::Result<Roster> {
        Ok(self.roster.lock().unwrap().clone())
    }
    fn set_roster(&self, s: &Roster) -> anyhow::Result<()> {
        *self.roster.lock().unwrap() = s.clone();
        Ok(())
    }
    fn load(&self) -> anyhow::Result<Vec<AccountRecord>> {
        Ok(self.recs.lock().unwrap().clone())
    }
    fn save(&self, recs: &[AccountRecord]) -> anyhow::Result<()> {
        let mut all = self.recs.lock().unwrap();
        for r in recs {
            all.retain(|a| a.name != r.name);
            all.push(r.clone());
        }
        Ok(())
    }
    fn cache(&self, name: &str) -> anyhow::Result<Option<String>> {
        Ok(self.caches.lock().unwrap().get(name).cloned())
    }
    fn set_cache(&self, name: &str, text: &str) -> anyhow::Result<()> {
        self.caches.lock().unwrap().insert(name.into(), text.into());
        Ok(())
    }
    fn remove(&self, name: &str) -> anyhow::Result<()> {
        self.caches.lock().unwrap().remove(name);
        self.recs.lock().unwrap().retain(|a| a.name != name);
        Ok(())
    }
}
