//! Whether a sign-in the browser caught is already in the vault (115): the
//! open accounts' logins for the same host and user name, compared with
//! the typed password in constant time; nothing leaves but the answer.

use spectra_vault_core::model::ItemKind;

use super::Vault;
use crate::autofill::matching::Target;
use crate::autofill::rules::{HOST_PORT, page_score};
use crate::secret::Secret;

/// What a caught sign-in is to the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    /// A login for this host and user name has this password already.
    Same,
    /// It has another password: `id` (`<account>:<item>`) and its name.
    Changed { id: String, name: String },
    /// Nothing for this host and user name.
    New,
}

impl Vault {
    pub fn saved_as(&self, target: Target, username: &str, password: &Secret) -> Saved {
        let Some(page) = target.page else {
            return Saved::New;
        };
        let mut changed = None;
        for (acc, item) in self.fill_items(target) {
            if item.kind != ItemKind::Login
                || page_score(item, page, target.default) < HOST_PORT
                || !item.username.eq_ignore_ascii_case(username.trim())
            {
                continue;
            }
            if item.password.as_ref() == Some(password) {
                return Saved::Same;
            }
            if item.editable && changed.is_none() {
                changed = Some(Saved::Changed {
                    id: format!("{acc}:{}", item.id),
                    name: item.name.clone(),
                });
            }
        }
        changed.unwrap_or(Saved::New)
    }
}
