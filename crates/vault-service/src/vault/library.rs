//! The Passwords app's view of the vault: every
//! item of the open accounts (Deleted too), folders and collections, the
//! security warnings and an item's facts. Privacy (sharing, 010): rows
//! keep names only, the detail no usernames, links, codes or passkeys.

use std::collections::HashMap;

use spectra_vault_core::library::{Group, LibraryItem, Link, PasskeyFact};
use spectra_vault_core::model::{ItemDetail, ItemKind};

use super::item::Item;
use super::{Vault, search, strength};

/// A folder or collection as a provider gives it (unscoped id).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupRaw {
    pub id: String,
    pub name: String,
    pub collection: bool,
}

/// The passwords used by more than one live login of the open accounts.
fn reused<'a>(items: impl Iterator<Item = &'a Item>) -> HashMap<&'a str, usize> {
    let mut n: HashMap<&str, usize> = HashMap::new();
    for i in items {
        if let Some(p) = live_password(i) {
            *n.entry(p).or_default() += 1;
        }
    }
    n.retain(|_, c| *c > 1);
    n
}

fn live_password(i: &Item) -> Option<&str> {
    (i.kind == ItemKind::Login && i.deleted.is_empty())
        .then(|| i.password.as_ref().map(|p| p.expose()))
        .flatten()
        .filter(|p| !p.is_empty())
}

/// (weak, reused) for one item.
fn warnings(i: &Item, reused: &HashMap<&str, usize>) -> (bool, bool) {
    match live_password(i) {
        Some(p) => (strength::weak(p), reused.contains_key(p)),
        None => (false, false),
    }
}

fn scoped(account: &str, id: &str) -> String {
    if id.is_empty() {
        String::new()
    } else {
        format!("{account}:{id}")
    }
}

impl Vault {
    /// Every item of the open accounts and their folders and collections.
    pub fn library(&self, private: bool) -> (Vec<LibraryItem>, Vec<Group>) {
        let all: Vec<(&str, &Item)> = self.all_items().collect();
        let reused = reused(all.iter().map(|(_, i)| *i));
        let items = all
            .iter()
            .map(|(acc, i)| {
                let (weak, re) = warnings(i, &reused);
                LibraryItem {
                    row: search::row(acc, i, false, private),
                    folder: scoped(acc, &i.folder),
                    collections: i.collections.iter().map(|c| scoped(acc, c)).collect(),
                    deleted: !i.deleted.is_empty(),
                    passkeys: i.passkeys.len() as u32,
                    weak,
                    reused: re,
                    revised: i.revised.clone(),
                }
            })
            .collect();
        let groups = self
            .open_groups()
            .map(|(acc, g)| Group {
                id: scoped(acc, &g.id),
                account: acc.to_string(),
                name: g.name.clone(),
                kind: if g.collection { "collection" } else { "folder" }.into(),
            })
            .collect();
        (items, groups)
    }

    fn group_name(&self, account: &str, id: &str) -> String {
        self.open_groups()
            .find(|(a, g)| *a == account && g.id == id)
            .map(|(_, g)| g.name.clone())
            .unwrap_or_default()
    }

    /// The detail's facts beyond the row (`detail` fills the rest).
    pub(super) fn facts(&self, account: &str, i: &Item, d: &mut ItemDetail, private: bool) {
        let all: Vec<&Item> = self.all_items().map(|(_, i)| i).collect();
        let reused = reused(all.into_iter());
        let (weak, re) = warnings(i, &reused);
        d.weak = weak;
        d.reused = re;
        d.folder = self.group_name(account, &i.folder);
        d.folder_id = scoped(account, &i.folder);
        d.collections = i
            .collections
            .iter()
            .map(|c| self.group_name(account, c))
            .filter(|n| !n.is_empty())
            .collect();
        d.history = i.history.len() as u32;
        d.password_changed = i.password_changed.clone();
        d.created = i.created.clone();
        d.revised = i.revised.clone();
        d.deleted = i.deleted.clone();
        d.editable = i.editable;
        d.server = self
            .record(account)
            .map(|r| crate::bitwarden::http::server_host(&r.server))
            .unwrap_or_default();
        if private {
            return;
        }
        d.links = i
            .uris
            .iter()
            .enumerate()
            .map(|(n, u)| Link {
                uri: u.clone(),
                rule: i.rules.get(n).copied().flatten(),
            })
            .collect();
        d.passkeys = i
            .passkeys
            .iter()
            .map(|p| PasskeyFact {
                rp_id: p.rp_id.clone(),
                user_name: p.user_name.clone(),
                created: p.creation_date.clone(),
            })
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::Secret;

    fn login(pw: &str) -> Item {
        Item {
            kind: ItemKind::Login,
            password: Some(Secret::text(pw.into())),
            ..Default::default()
        }
    }

    #[test]
    fn reused_and_weak() {
        let a = login("c7#Qm-vT2pX!r9Lw");
        let b = login("c7#Qm-vT2pX!r9Lw");
        let c = login("hunter2");
        let mut d = login("hunter2");
        d.deleted = "2026-11-01T00:00:00Z".into();
        let r = reused([&a, &b, &c, &d].into_iter());
        assert_eq!(warnings(&a, &r), (false, true));
        assert_eq!(
            warnings(&c, &r),
            (true, false),
            "a deleted twin does not count"
        );
        assert_eq!(
            warnings(&d, &r),
            (false, false),
            "deleted items get no warnings"
        );
    }
}
