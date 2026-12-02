//! The accounts the vault lists (106): vault.toml's declared ones (locked,
//! "managed by vault.toml") merged with the app's (the kit's
//! accounts.json), each signed in or not. An account is signed in when its
//! keys are there and were made for its server and email (a declared
//! account whose email changed in the config needs a sign-in again).

use spectra_accounts::{Account, Declared, Store, merge};
use spectra_vault_core::model::{AccountInfo, Status};

use crate::vault::provider::AccountRecord;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Roster {
    pub list: Vec<Account>,
}

fn norm_url(u: &str) -> &str {
    u.trim().trim_end_matches('/')
}

/// The keys were made for this account's server and email.
pub fn matches(a: &Account, rec: &AccountRecord) -> bool {
    norm_url(a.str("url").unwrap_or_default()) == norm_url(&rec.server)
        && a.str("email")
            .unwrap_or_default()
            .eq_ignore_ascii_case(rec.email.trim())
}

impl Roster {
    pub fn new(declared: &[Declared], store: &Store) -> Self {
        Self {
            list: merge(declared, store),
        }
    }

    pub fn find(&self, name: &str) -> Option<&Account> {
        self.list.iter().find(|a| a.name == name)
    }

    /// Listed, and its keys fit it.
    pub fn usable(&self, rec: &AccountRecord) -> bool {
        self.find(&rec.name).is_some_and(|a| matches(a, rec))
    }

    /// What the clients see: every listed account, in the merge's order.
    /// `open`: the vault's own view of its signed-in accounts; `rec` finds
    /// an account's keys.
    pub fn infos(
        &self,
        open: &[AccountInfo],
        rec: impl Fn(&str) -> Option<AccountRecord>,
        private: bool,
        managed_by: &str,
        keyring: bool,
    ) -> Vec<AccountInfo> {
        self.list
            .iter()
            .map(|a| {
                let url = a.str("url").unwrap_or_default().to_string();
                let signed = rec(&a.name).is_some_and(|r| matches(a, &r));
                let mut i = match open.iter().find(|i| i.name == a.name) {
                    Some(i) if signed => i.clone(),
                    _ => AccountInfo {
                        name: a.name.clone(),
                        email: a.str("email").unwrap_or_default().to_string(),
                        server: spectra_accounts::wire::host(&url),
                        status: Status::Locked,
                        ..Default::default()
                    },
                };
                if private {
                    i.email.clear();
                }
                i.kind = a.kind.clone();
                i.url = if private { String::new() } else { url };
                i.source = a.source.as_str().into();
                i.locked = if a.managed() {
                    a.locked.clone()
                } else {
                    Vec::new()
                };
                i.managed_by = if a.managed() {
                    managed_by.into()
                } else {
                    String::new()
                };
                i.login = if signed { "ok" } else { "needed" }.into();
                i.auth = "password".into();
                i.keyring = keyring && signed;
                i
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spectra_accounts::Fields;
    use spectra_accounts::store::Stored;

    fn fields(url: &str, email: &str) -> Fields {
        let mut f = Fields::new();
        f.insert("url".into(), url.into());
        f.insert("email".into(), email.into());
        f
    }

    fn rec(name: &str, url: &str, email: &str) -> AccountRecord {
        AccountRecord {
            name: name.into(),
            server: url.into(),
            email: email.into(),
            ..Default::default()
        }
    }

    #[test]
    fn declared_locked_and_sign_in_needed_until_keys_fit() {
        let mut store = Store::default();
        store
            .add(Stored {
                name: "personal".into(),
                kind: "bitwarden".into(),
                adopted: false,
                fields: fields("http://127.0.0.1:1", "a@x"),
            })
            .unwrap();
        let declared = [Declared {
            name: "work".into(),
            kind: "bitwarden".into(),
            fields: fields("https://vault.bitwarden.eu", "me@work.org"),
        }];
        let r = Roster::new(&declared, &store);
        let open = [AccountInfo {
            name: "personal".into(),
            email: "a@x".into(),
            status: Status::Unlocked,
            items: 3,
            ..Default::default()
        }];
        let keys = |n: &str| match n {
            "personal" => Some(rec("personal", "http://127.0.0.1:1/", "A@x")),
            "work" => Some(rec("work", "https://vault.bitwarden.eu", "old@work.org")),
            _ => None,
        };
        let i = r.infos(&open, keys, false, "vault.toml", true);
        assert_eq!(i[0].name, "work");
        assert_eq!(i[0].source, "config");
        assert_eq!(i[0].managed_by, "vault.toml");
        assert!(i[0].locked.contains(&"email".to_string()));
        // Keys for another email: sign in needed, never opened.
        assert_eq!(i[0].login, "needed");
        assert_eq!(i[0].status, Status::Locked);
        assert!(!i[0].keyring);
        assert_eq!(i[0].server, "vault.bitwarden.eu");
        assert_eq!(i[1].name, "personal");
        assert_eq!((i[1].source.as_str(), i[1].login.as_str()), ("app", "ok"));
        assert_eq!((i[1].status, i[1].items), (Status::Unlocked, 3));
        assert!(i[1].managed_by.is_empty() && i[1].locked.is_empty() && i[1].keyring);
        assert!(r.usable(&rec("personal", "http://127.0.0.1:1", "a@x")));
        assert!(!r.usable(&rec("work", "https://vault.bitwarden.eu", "old@work.org")));
        assert!(!r.usable(&rec("gone", "x", "y")));
        // Private: no email, no address.
        let i = r.infos(&open, keys, true, "vault.toml", false);
        assert!(i.iter().all(|a| a.email.is_empty() && a.url.is_empty()));
    }
}
