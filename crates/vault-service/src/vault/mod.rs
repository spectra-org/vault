//! The vault (105): every account, locked or open, and what the service
//! asks of them. Slow work (KDFs, the network) happens outside, on the
//! blocking pool: the service takes what it needs (`record`,
//! `take_session`), runs the provider, and hands the result back
//! (`opened`, `synced`). A lock in between wins (generations).

pub mod fake;
pub mod item;
pub mod library;
pub mod passkey;
pub mod passkeys;
pub mod provider;
pub mod saved;
pub mod scopes;
pub mod search;
pub mod strength;
pub mod write;

use std::sync::Arc;

use anyhow::{Context, anyhow};
use spectra_vault_core::model::{AccountInfo, Code, Field, ItemDetail, ItemKind, ItemRow, Status};

use crate::accounts::AccountStore;
use crate::secret::Secret;
use crate::totp;
use item::Item;
use provider::{AccountRecord, Session};

struct Open {
    session: Option<Box<dyn Session>>,
    items: Vec<Item>,
    groups: Vec<library::GroupRaw>,
}

pub struct Account {
    pub rec: AccountRecord,
    open: Option<Open>,
    pub error: Option<String>,
    generation: u64,
}

impl Account {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

pub struct Vault {
    accounts: Vec<Account>,
    store: Arc<dyn AccountStore>,
    /// Bumped whenever the open accounts' items change (the app reloads).
    revision: u64,
    /// Which apps see which accounts (114).
    scopes: crate::scopes::Scopes,
}

/// `<account>:<id>` → (account, id).
pub fn split_id(id: &str) -> Option<(&str, &str)> {
    id.split_once(':')
}

impl Vault {
    pub fn load(store: Arc<dyn AccountStore>) -> anyhow::Result<Self> {
        let accounts = store
            .load()?
            .into_iter()
            .map(|rec| Account {
                rec,
                open: None,
                error: None,
                generation: 0,
            })
            .collect();
        let scopes = crate::scopes::Scopes::parse(store.scopes().ok().flatten().as_deref());
        Ok(Self {
            accounts,
            store,
            revision: 0,
            scopes,
        })
    }

    /// The account files (the service also keeps the roster there, 106).
    pub fn store(&self) -> Arc<dyn AccountStore> {
        self.store.clone()
    }

    fn save(&self) -> anyhow::Result<()> {
        let recs: Vec<AccountRecord> = self.accounts.iter().map(|a| a.rec.clone()).collect();
        self.store.save(&recs)
    }

    fn get(&self, name: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.rec.name == name)
    }

    fn get_mut(&mut self, name: &str) -> Option<&mut Account> {
        self.accounts.iter_mut().find(|a| a.rec.name == name)
    }

    pub fn names(&self) -> Vec<String> {
        self.accounts.iter().map(|a| a.rec.name.clone()).collect()
    }

    pub fn record(&self, name: &str) -> Option<AccountRecord> {
        self.get(name).map(|a| a.rec.clone())
    }

    pub fn is_open(&self, name: &str) -> bool {
        self.get(name).is_some_and(Account::is_open)
    }

    pub fn any_open(&self) -> bool {
        self.accounts.iter().any(Account::is_open)
    }

    pub fn info(&self, private: bool) -> Vec<AccountInfo> {
        self.accounts
            .iter()
            .map(|a| AccountInfo {
                name: a.rec.name.clone(),
                email: if private {
                    String::new()
                } else {
                    a.rec.email.clone()
                },
                server: crate::bitwarden::http::server_host(&a.rec.server),
                status: if a.is_open() {
                    Status::Unlocked
                } else {
                    Status::Locked
                },
                items: a.open.as_ref().map_or(0, |o| o.items.len()),
                pin: a.rec.pin.is_some(),
                synced: a.rec.synced,
                error: a.error.clone(),
                // The roster's part (106): `service::signin`.
                ..Default::default()
            })
            .collect()
    }

    /// A new account after a login (replaces one of the same name).
    pub fn add(&mut self, rec: AccountRecord, session: Box<dyn Session>) -> anyhow::Result<()> {
        self.accounts.retain(|a| a.rec.name != rec.name);
        self.store.remove(&rec.name)?;
        self.revision += 1;
        self.accounts.push(Account {
            rec,
            open: Some(Open {
                session: Some(session),
                items: Vec::new(),
                groups: Vec::new(),
            }),
            error: None,
            generation: 1,
        });
        self.save()
    }

    pub fn remove(&mut self, name: &str) -> anyhow::Result<bool> {
        let before = self.accounts.len();
        self.accounts.retain(|a| a.rec.name != name);
        if before == self.accounts.len() {
            return Ok(false);
        }
        self.store.remove(name)?;
        self.save()?;
        if self.scopes.accounts.contains_key(name) {
            self.change_scopes(|s| s.remove_account(name))?;
        }
        Ok(true)
    }

    /// An unlock went through: decrypts the cache (none yet: no items until
    /// the first sync).
    pub fn opened(&mut self, name: &str, session: Box<dyn Session>) -> anyhow::Result<()> {
        let cache = self.store.cache(name)?;
        let (items, groups) = match &cache {
            Some(c) => (session.items(c)?, session.groups(c)),
            None => (Vec::new(), Vec::new()),
        };
        self.revision += 1;
        let a = self
            .get_mut(name)
            .ok_or_else(|| anyhow!("no account {name}"))?;
        a.generation += 1;
        a.error = None;
        a.open = Some(Open {
            session: Some(session),
            items,
            groups,
        });
        Ok(())
    }

    /// Locks one account or all: drops keys and items. True when one was open.
    pub fn lock(&mut self, name: Option<&str>) -> bool {
        let mut any = false;
        for a in &mut self.accounts {
            if name.is_none_or(|n| n == a.rec.name) && a.open.take().is_some() {
                a.generation += 1;
                any = true;
            }
        }
        if any {
            self.revision += 1;
        }
        any
    }

    /// The session to sync with, while the items stay usable.
    pub fn take_session(&mut self, name: &str) -> Option<(Box<dyn Session>, AccountRecord, u64)> {
        let a = self.get_mut(name)?;
        let s = a.open.as_mut()?.session.take()?;
        Some((s, a.rec.clone(), a.generation))
    }

    /// A sync came back (or failed). Ignored when the account was locked
    /// or opened again meanwhile.
    pub fn synced(
        &mut self,
        name: &str,
        generation: u64,
        session: Box<dyn Session>,
        rec: AccountRecord,
        result: anyhow::Result<String>,
    ) -> anyhow::Result<()> {
        let store = self.store.clone();
        let Some(a) = self.accounts.iter_mut().find(|a| a.rec.name == name) else {
            return Ok(());
        };
        if a.generation != generation || a.open.is_none() {
            return Ok(());
        }
        a.rec.refresh = rec.refresh;
        let r = match result {
            Ok(text) => session.items(&text).and_then(|items| {
                store.set_cache(name, &text)?;
                a.rec.synced = totp::now();
                Ok((items, session.groups(&text)))
            }),
            Err(e) => Err(e),
        };
        let open = a.open.as_mut().context("locked")?;
        match r {
            Ok((items, groups)) => {
                open.items = items;
                open.groups = groups;
                a.error = None;
                self.revision += 1;
            }
            Err(e) => a.error = Some(format!("{e:#}").chars().take(160).collect()),
        }
        open.session = Some(session);
        self.save()
    }

    pub fn set_pin(&mut self, name: &str, wrapped: Option<String>) -> anyhow::Result<()> {
        let a = self
            .get_mut(name)
            .ok_or_else(|| anyhow!("no account {name}"))?;
        a.rec.pin = wrapped;
        self.save()
    }

    /// Runs `f` with an open account's session (PIN wrap, keyring key).
    pub fn with_session<T>(
        &self,
        name: &str,
        f: impl FnOnce(&dyn Session, &AccountRecord) -> T,
    ) -> Option<T> {
        let a = self.get(name)?;
        let s = a.open.as_ref()?.session.as_deref()?;
        Some(f(s, &a.rec))
    }

    /// The open accounts' live items (not in Deleted): what search,
    /// fill, passkeys and the SSH agent use.
    fn open_items(&self) -> impl Iterator<Item = (&str, &Item)> {
        self.all_items().filter(|(_, i)| i.deleted.is_empty())
    }

    /// The live items a fill may offer for `target`: of the accounts
    /// `matching::accounts` allows for its window and page.
    fn fill_items(
        &self,
        target: crate::autofill::matching::Target,
    ) -> impl Iterator<Item = (&str, &Item)> {
        let open = self
            .accounts
            .iter()
            .filter(|a| a.open.is_some())
            .map(|a| a.rec.name.as_str())
            .collect();
        let host = target.page.map(|p| p.host);
        let allowed = crate::autofill::matching::accounts(&self.scopes, target.class, host, open);
        self.open_items().filter(move |(a, _)| allowed.contains(a))
    }

    /// Every item of the open accounts, Deleted too (the Passwords app).
    fn all_items(&self) -> impl Iterator<Item = (&str, &Item)> {
        self.accounts
            .iter()
            .filter_map(|a| a.open.as_ref().map(|o| (a.rec.name.as_str(), o)))
            .flat_map(|(n, o)| o.items.iter().map(move |i| (n, i)))
    }

    fn open_groups(&self) -> impl Iterator<Item = (&str, &library::GroupRaw)> {
        self.accounts
            .iter()
            .filter_map(|a| a.open.as_ref().map(|o| (a.rec.name.as_str(), o)))
            .flat_map(|(n, o)| o.groups.iter().map(move |g| (n, g)))
    }

    /// Bumped whenever the open accounts' items change.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn search(&self, query: &str, app: &str, private: bool, limit: usize) -> Vec<ItemRow> {
        search::search(self.open_items(), query, app, private, limit)
    }

    /// The logins a Fill (WL1) offers.
    pub fn fill_candidates(
        &self,
        target: crate::autofill::matching::Target,
        private: bool,
    ) -> Vec<ItemRow> {
        crate::autofill::matching::candidates(
            self.fill_items(target),
            target,
            private,
            crate::autofill::matching::LIMIT,
        )
    }

    /// The logins the autofill bubble offers (AF1): only matches, never
    /// the fallback; and how many more there are.
    pub fn autofill_matches(
        &self,
        target: crate::autofill::matching::Target,
        private: bool,
    ) -> (Vec<ItemRow>, usize) {
        crate::autofill::matching::bubble(self.fill_items(target), target, private)
    }

    /// The fill key's direct fill: the one clearly best login's id.
    pub fn autofill_best(&self, target: crate::autofill::matching::Target) -> Option<String> {
        crate::autofill::matching::best(self.fill_items(target), target).map(|r| r.id)
    }

    /// The bubble under "Other logins…": every match, and every login for
    /// its search.
    pub fn autofill_expanded(
        &self,
        target: crate::autofill::matching::Target,
        private: bool,
    ) -> (Vec<ItemRow>, Vec<ItemRow>) {
        use crate::autofill::matching::{everything, expanded};
        (
            expanded(self.fill_items(target), target, private),
            everything(self.fill_items(target), private),
        )
    }

    pub fn item(&self, id: &str) -> Option<(&str, &Item)> {
        let (acc, raw) = split_id(id)?;
        self.all_items().find(|(a, i)| *a == acc && i.id == raw)
    }

    /// One field's secret; the TOTP code is made now.
    pub fn secret(&self, id: &str, field: Field) -> anyhow::Result<Secret> {
        let (_, item) = self
            .item(id)
            .ok_or_else(|| anyhow!("no such item (locked?)"))?;
        let s = match field {
            Field::Totp => item
                .totp
                .as_ref()
                .and_then(|t| totp::parse(t.expose()))
                .map(|spec| Secret::text(totp::code(&spec, totp::now()).code)),
            other => item.secret(other),
        };
        s.ok_or_else(|| anyhow!("the item has no {}", field_name(field)))
    }

    /// The codes for these rows (those with TOTP), in one pass over the
    /// items (not one lookup per row).
    pub fn codes(&self, rows: &[ItemRow]) -> Vec<(String, Code)> {
        let want: std::collections::HashSet<&str> = rows
            .iter()
            .filter(|r| r.has_totp)
            .map(|r| r.id.as_str())
            .collect();
        if want.is_empty() {
            return Vec::new();
        }
        let now = totp::now();
        let mut out: Vec<(String, Code)> = self
            .open_items()
            .filter_map(|(a, i)| {
                let id = format!("{a}:{}", i.id);
                if !want.contains(id.as_str()) {
                    return None;
                }
                let spec = totp::parse(i.totp.as_ref()?.expose())?;
                Some((id, totp::code(&spec, now)))
            })
            .collect();
        let order: std::collections::HashMap<&str, usize> = rows
            .iter()
            .enumerate()
            .map(|(n, r)| (r.id.as_str(), n))
            .collect();
        out.sort_by_key(|(id, _)| order.get(id.as_str()).copied());
        out
    }

    pub fn code(&self, id: &str) -> Option<Code> {
        let (_, item) = self.item(id)?;
        let spec = totp::parse(item.totp.as_ref()?.expose())?;
        Some(totp::code(&spec, totp::now()))
    }

    pub fn detail(&self, id: &str, private: bool) -> Option<ItemDetail> {
        let (acc, item) = self.item(id)?;
        let mut d = ItemDetail {
            row: search::row(acc, item, false, private),
            username: if private {
                String::new()
            } else {
                item.username.clone()
            },
            uris: if private {
                Vec::new()
            } else {
                item.uris.clone()
            },
            code: if private { None } else { self.code(id) },
            fingerprint: item.ssh_fingerprint.clone(),
            has_notes: item.notes.is_some(),
            ..Default::default()
        };
        self.facts(acc, item, &mut d, private);
        Some(d)
    }

    /// An item's earlier passwords (newest first).
    pub fn history(&self, id: &str) -> Option<Vec<(String, Secret)>> {
        let (_, item) = self.item(id)?;
        Some(
            item.history
                .iter()
                .map(|(d, s)| (d.clone(), s.duplicate()))
                .collect(),
        )
    }

    /// Bumps the revision (an item write went through).
    pub fn touched(&mut self) {
        self.revision += 1;
    }

    /// Every open account's SSH keys: (account, item).
    pub fn ssh_keys(&self) -> Vec<(&str, &Item)> {
        self.open_items()
            .filter(|(_, i)| i.kind == ItemKind::SshKey && i.ssh_private.is_some())
            .collect()
    }
}

pub fn field_name(f: Field) -> &'static str {
    match f {
        Field::Password => "password",
        Field::Username => "username",
        Field::Totp => "TOTP code",
        Field::Login => "login",
        Field::Notes => "notes",
        Field::CardNumber => "card number",
        Field::CardCode => "security code",
        Field::PublicKey => "public key",
        Field::TotpKey => "authenticator key",
    }
}

#[cfg(test)]
mod tests;
