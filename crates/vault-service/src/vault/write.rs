//! Changes to items (the Passwords app): what a provider's
//! `Session::write` gets. Ids are unscoped (the account is the session's).
//! Every `Option` left `None` keeps the item's value; a secret set to ""
//! clears it.

use spectra_vault_core::library::ItemEdit;
use spectra_vault_core::model::ItemKind;

use crate::secret::Secret;

#[derive(Debug, Default)]
pub struct ItemChange {
    /// None: a new item.
    pub id: Option<String>,
    pub kind: ItemKind,
    pub name: Option<String>,
    pub username: Option<String>,
    pub password: Option<Secret>,
    pub totp: Option<Secret>,
    pub notes: Option<Secret>,
    /// (uri, match rule).
    pub links: Option<Vec<(String, Option<u8>)>>,
    /// Unscoped folder id, "" none.
    pub folder: Option<String>,
    pub favorite: Option<bool>,
}

#[derive(Debug)]
pub enum ItemWrite {
    Save(Box<ItemChange>),
    /// To Deleted (the trash).
    Delete(String),
    /// For good (from Deleted).
    Purge(String),
    Restore(String),
}

impl ItemChange {
    /// From the app's edit; `id` and `folder` already unscoped.
    pub fn from_edit(e: ItemEdit, id: Option<String>, folder: Option<String>) -> Self {
        Self {
            id,
            kind: e.kind,
            name: e.name.map(|n| n.trim().to_string()),
            username: e.username,
            password: e.password.map(Secret::text),
            totp: e.totp.map(|t| Secret::text(t.trim().to_string())),
            notes: e.notes.map(Secret::text),
            links: e.links.map(|l| {
                l.into_iter()
                    .map(|x| (x.uri.trim().to_string(), x.rule))
                    .filter(|(u, _)| !u.is_empty())
                    .collect()
            }),
            folder,
            favorite: e.favorite,
        }
    }

    /// What a new item needs: a name, and a kind the app can make.
    pub fn check_new(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            matches!(self.kind, ItemKind::Login | ItemKind::Note),
            "new items are logins or notes"
        );
        anyhow::ensure!(
            self.name.as_deref().is_some_and(|n| !n.is_empty()),
            "a new item needs a name"
        );
        Ok(())
    }
}
