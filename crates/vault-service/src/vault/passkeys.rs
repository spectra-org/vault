//! What the passkey runtime (105 phase 3, `crate::fido`) asks of the
//! vault: matching passkeys, logins a new one can go on, the accounts.

use spectra_vault_core::model::ItemKind;
use spectra_vault_core::sheet::SaveTarget;

use super::Vault;
use super::item::host;
use super::passkey::{Passkey, host_matches};

/// A stored passkey that fits a request.
#[derive(Debug)]
pub struct Candidate {
    pub account: String,
    /// Unscoped item id.
    pub item: String,
    pub item_name: String,
    pub passkey: Passkey,
}

impl Candidate {
    /// `<account>:<item>:<credential id>` (the sheet's choice id).
    pub fn choice_id(&self) -> String {
        format!(
            "{}:{}:{}",
            self.account, self.item, self.passkey.credential_id
        )
    }
}

impl Vault {
    /// Open accounts' passkeys for `rp_id`; with `allow` non-empty only
    /// those credential ids.
    pub fn passkeys_for(&self, rp_id: &str, allow: &[Vec<u8>]) -> Vec<Candidate> {
        self.open_items()
            .flat_map(|(acc, item)| item.passkeys.iter().map(move |p| (acc, item, p)))
            .filter(|(_, _, p)| p.rp_id.eq_ignore_ascii_case(rp_id))
            .filter(|(_, _, p)| {
                allow.is_empty() || p.id_bytes().is_some_and(|id| allow.contains(&id))
            })
            .map(|(acc, item, p)| Candidate {
                account: acc.to_string(),
                item: item.id.clone(),
                item_name: item.name.clone(),
                passkey: p.duplicate(),
            })
            .collect()
    }

    /// Every discoverable passkey of the open accounts (credential
    /// management lists them, TW1).
    pub fn discoverable_passkeys(&self) -> Vec<Candidate> {
        self.open_items()
            .flat_map(|(acc, item)| item.passkeys.iter().map(move |p| (acc, item, p)))
            .filter(|(_, _, p)| p.discoverable && !p.rp_id.is_empty())
            .map(|(acc, item, p)| Candidate {
                account: acc.to_string(),
                item: item.id.clone(),
                item_name: item.name.clone(),
                passkey: p.duplicate(),
            })
            .collect()
    }

    /// Whether an open account holds credential `id` for `rp_id`.
    pub fn holds_passkey(&self, rp_id: &str, id: &[u8]) -> bool {
        !self.passkeys_for(rp_id, &[id.to_vec()]).is_empty()
    }

    /// Logins in open accounts whose URIs belong to `rp_id`.
    pub fn save_targets(&self, rp_id: &str) -> Vec<SaveTarget> {
        self.open_items()
            .filter(|(_, i)| i.kind == ItemKind::Login)
            .filter(|(_, i)| {
                i.uris
                    .iter()
                    .filter_map(|u| host(u))
                    .any(|h| host_matches(&h, rp_id))
            })
            .map(|(acc, i)| SaveTarget {
                id: format!("{acc}:{}", i.id),
                account: acc.to_string(),
                name: i.name.clone(),
                username: i.username.clone(),
                has_passkey: i
                    .passkeys
                    .iter()
                    .any(|p| p.rp_id.eq_ignore_ascii_case(rp_id)),
            })
            .collect()
    }

    /// Names of open and of locked accounts.
    pub fn open_and_locked(&self) -> (Vec<String>, Vec<String>) {
        let (open, locked): (Vec<_>, Vec<_>) = self.accounts.iter().partition(|a| a.is_open());
        let names = |v: Vec<&super::Account>| v.iter().map(|a| a.rec.name.clone()).collect();
        (names(open), names(locked))
    }

    /// Returns a session taken with `take_session` without new items (a
    /// write that failed); dropped when the account locked meanwhile.
    pub fn give_back(
        &mut self,
        name: &str,
        generation: u64,
        session: Box<dyn super::provider::Session>,
        rec: super::provider::AccountRecord,
    ) {
        if let Some(a) = self.get_mut(name)
            && a.generation == generation
            && let Some(open) = a.open.as_mut()
        {
            open.session = Some(session);
            if a.rec.refresh != rec.refresh {
                a.rec.refresh = rec.refresh;
                if let Err(e) = self.save() {
                    eprintln!("vault: {name}: {e:#}");
                }
            }
        }
    }

    /// The account's cached sync (still encrypted).
    pub fn cached_sync(&self, name: &str) -> anyhow::Result<Option<String>> {
        self.store.cache(name)
    }
}
