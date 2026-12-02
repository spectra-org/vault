//! Which apps see which accounts (114): per account no rule (every app),
//! `only` some window classes or every class `except` some. App state
//! (`scopes.json` beside the accounts, through `AccountStore`), set in the
//! Passwords app; classes only, never titles. `learn` counts fills per
//! class and account and makes the one-time "Only <account> here?".

mod learn;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use spectra_vault_core::model::{AppScope, AppUse};

/// One account's rule; no rule: every app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    Only(BTreeSet<String>),
    Except(BTreeSet<String>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scopes {
    #[serde(default)]
    pub accounts: BTreeMap<String, Rule>,
    /// Fills per class and account.
    #[serde(default)]
    pub fills: BTreeMap<String, BTreeMap<String, u32>>,
    /// Classes added by hand: listed before their first fill.
    #[serde(default)]
    pub added: BTreeSet<String>,
    /// Classes the suggestion was offered in: never again.
    #[serde(default)]
    pub asked: BTreeSet<String>,
}

/// How classes compare: trimmed, lowercased (Hyprland's classes are as
/// the app says them; `--name zen-work` gives `zen-work`).
pub fn norm(class: &str) -> String {
    class.trim().to_lowercase()
}

impl Scopes {
    /// The file's text; a broken file: no rules (logged), never a stop.
    pub fn parse(text: Option<&str>) -> Self {
        match text.map(serde_json::from_str::<Self>) {
            Some(Ok(s)) => s,
            Some(Err(e)) => {
                eprintln!("vault: scopes.json: {e}; no app rules");
                Self::default()
            }
            None => Self::default(),
        }
    }

    pub fn text(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// The account's logins may be offered in this app.
    pub fn allows(&self, account: &str, class: &str) -> bool {
        let c = norm(class);
        match self.accounts.get(account) {
            None => true,
            Some(Rule::Only(l)) => l.contains(&c),
            Some(Rule::Except(l)) => !l.contains(&c),
        }
    }

    /// Every class the app lists: filled into, named by a rule, added.
    pub fn known(&self) -> BTreeSet<String> {
        let mut k: BTreeSet<String> = self.fills.keys().cloned().collect();
        k.extend(self.added.iter().cloned());
        for r in self.accounts.values() {
            let (Rule::Only(l) | Rule::Except(l)) = r;
            k.extend(l.iter().cloned());
        }
        k
    }

    /// One app's switch on an account's page.
    pub fn set_app(&mut self, account: &str, class: &str, on: bool) {
        let c = norm(class);
        if c.is_empty() {
            return;
        }
        self.added.insert(c.clone());
        match self.accounts.get_mut(account) {
            None if on => {}
            None => {
                self.accounts
                    .insert(account.into(), Rule::Except([c].into()));
            }
            Some(Rule::Only(l)) => {
                if on {
                    l.insert(c);
                } else {
                    l.remove(&c);
                }
            }
            Some(Rule::Except(l)) => {
                if on {
                    l.remove(&c);
                } else {
                    l.insert(c);
                }
            }
        }
        self.tidy(account);
    }

    /// The "Other apps" switch: the listed apps keep what they show.
    pub fn set_others(&mut self, account: &str, on: bool) {
        let known = self.known();
        let next = match (self.accounts.get(account), on) {
            (None, false) => Some(Rule::Only(known)),
            (Some(Rule::Except(l)), false) => Some(Rule::Only(&known - l)),
            (Some(Rule::Only(l)), true) => Some(Rule::Except(&known - l)),
            _ => None,
        };
        if let Some(r) = next {
            self.accounts.insert(account.into(), r);
        }
        self.tidy(account);
    }

    /// `except` nothing is no rule.
    fn tidy(&mut self, account: &str) {
        if matches!(self.accounts.get(account), Some(Rule::Except(l)) if l.is_empty()) {
            self.accounts.remove(account);
        }
    }

    /// Drops an app from every list and count.
    pub fn forget(&mut self, class: &str) {
        let c = norm(class);
        self.fills.remove(&c);
        self.added.remove(&c);
        self.asked.remove(&c);
        let names: Vec<String> = self.accounts.keys().cloned().collect();
        for r in self.accounts.values_mut() {
            let (Rule::Only(l) | Rule::Except(l)) = r;
            l.remove(&c);
        }
        for n in names {
            self.tidy(&n);
        }
    }

    /// An account went away: its rule and counts with it.
    pub fn remove_account(&mut self, account: &str) {
        self.accounts.remove(account);
        for m in self.fills.values_mut() {
            m.remove(account);
        }
    }

    /// The account's page: "Other apps" and a switch per known app.
    pub fn view(&self, account: &str) -> AppScope {
        AppScope {
            others: !matches!(self.accounts.get(account), Some(Rule::Only(_))),
            apps: self
                .known()
                .into_iter()
                .map(|c| AppUse {
                    on: self.allows(account, &c),
                    fills: self
                        .fills
                        .get(&c)
                        .and_then(|m| m.get(account))
                        .copied()
                        .unwrap_or(0),
                    class: c,
                })
                .collect(),
            suggest: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
