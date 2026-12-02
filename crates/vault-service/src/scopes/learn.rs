//! The learned suggestion (114): after `after` fills from one account in
//! an app, none from another there, and more than one account allowed
//! there, the next bubble asks once "Only <account> here?".

use super::{Scopes, norm};

impl Scopes {
    /// A fill from `account` went into `class`.
    pub fn record(&mut self, class: &str, account: &str) {
        let c = norm(class);
        if c.is_empty() || account.is_empty() {
            return;
        }
        *self
            .fills
            .entry(c)
            .or_default()
            .entry(account.into())
            .or_default() += 1;
    }

    /// The account to suggest for `class` among `accounts` (every account,
    /// locked or not); None: nothing to ask (or asked before).
    pub fn suggestion(&self, class: &str, accounts: &[&str], after: u32) -> Option<String> {
        let c = norm(class);
        if after == 0 || c.is_empty() || self.asked.contains(&c) {
            return None;
        }
        let allowed: Vec<&str> = accounts
            .iter()
            .copied()
            .filter(|a| self.allows(a, &c))
            .collect();
        if allowed.len() < 2 {
            return None;
        }
        let counts = self.fills.get(&c)?;
        let used: Vec<(&str, u32)> = allowed
            .iter()
            .map(|a| (*a, counts.get(*a).copied().unwrap_or(0)))
            .filter(|(_, n)| *n > 0)
            .collect();
        match used.as_slice() {
            [(a, n)] if *n >= after => Some(a.to_string()),
            _ => None,
        }
    }

    /// Every (class, account) to suggest now, by class.
    pub fn suggestions(&self, accounts: &[&str], after: u32) -> Vec<(String, String)> {
        self.known()
            .into_iter()
            .filter_map(|c| self.suggestion(&c, accounts, after).map(|a| (c, a)))
            .collect()
    }

    /// The suggestion was shown in `class`: never again there.
    pub fn mark_asked(&mut self, class: &str) {
        let c = norm(class);
        if !c.is_empty() {
            self.asked.insert(c);
        }
    }

    /// "Use only <account> here": that account on in `class`, every other
    /// of `accounts` off.
    pub fn use_only(&mut self, class: &str, account: &str, accounts: &[&str]) {
        for a in accounts {
            self.set_app(a, class, *a == account);
        }
        self.mark_asked(class);
    }
}
