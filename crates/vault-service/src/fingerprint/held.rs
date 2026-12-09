//! The user keys held for a finger unlock (V-A, decision 171): one per
//! account, kept only after an interactive unlock (master password or PIN)
//! in this service's run, in a `Secret` (locked in RAM, zeroed on drop; the
//! process is not dumpable, see `service::serve`). Dropped after
//! `max_age_h` (boot time: suspended time counts), after `TRIES` failed
//! fingers in a row, on a `lock` with `forget`, before a sleep that may
//! hibernate (and every suspend with `forget_on_suspend`), when the
//! account signs out and when fingerprint unlock is switched off. Never
//! written, logged or sent: `key` hands a copy to the provider's unlock only.

use std::collections::HashMap;

use crate::secret::Secret;

/// Failed fingers in a row until the held key is dropped.
pub const TRIES: u8 = 3;

/// Why an account has no held key (the sheet's "needs unlock" note).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// None was kept in this run (the service started since).
    Restart,
    Expired,
    Forgotten,
    Tries,
    Sleep,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::Restart => "restart",
            Why::Expired => "expired",
            Why::Forgotten => "forgotten",
            Why::Tries => "tries",
            Why::Sleep => "sleep",
        }
    }
}

struct Held {
    key: Secret,
    /// Boot-time seconds of the unlock that kept it.
    since: u64,
}

#[derive(Default)]
pub struct HeldKeys {
    held: HashMap<String, Held>,
    fails: HashMap<String, u8>,
    gone: HashMap<String, Why>,
}

impl std::fmt::Debug for HeldKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut names: Vec<&String> = self.held.keys().collect();
        names.sort();
        write!(f, "HeldKeys({names:?})")
    }
}

impl HeldKeys {
    /// An interactive unlock of `account` went through: keep its key.
    pub fn arm(&mut self, account: &str, key: Secret, now: u64) {
        self.held
            .insert(account.to_string(), Held { key, since: now });
        self.fails.remove(account);
        self.gone.remove(account);
    }

    pub fn has(&self, account: &str) -> bool {
        self.held.contains_key(account)
    }

    /// A copy for one unlock (dropped, zeroed, right after it).
    pub fn key(&self, account: &str) -> Option<Secret> {
        self.held.get(account).map(|h| h.key.duplicate())
    }

    /// Why `account` has no key now.
    pub fn why(&self, account: &str) -> Why {
        self.gone.get(account).copied().unwrap_or(Why::Restart)
    }

    /// Tries left before a finger is off for `account`.
    pub fn tries_left(&self, account: &str) -> u8 {
        TRIES.saturating_sub(self.fails.get(account).copied().unwrap_or(0))
    }

    /// A finger did not match for `account`: the tries left; at 0 its key
    /// is gone.
    pub fn fail(&mut self, account: &str) -> u8 {
        let n = self.fails.entry(account.to_string()).or_default();
        *n = n.saturating_add(1);
        let left = TRIES.saturating_sub(*n);
        if left == 0 {
            self.forget(Some(account), Why::Tries);
        }
        left
    }

    /// A finger matched: the count starts again.
    pub fn matched(&mut self, account: &str) {
        self.fails.remove(account);
    }

    /// Drops one account's key or all; true when one was held.
    pub fn forget(&mut self, account: Option<&str>, why: Why) -> bool {
        let names: Vec<String> = self
            .held
            .keys()
            .filter(|n| account.is_none_or(|a| a == n.as_str()))
            .cloned()
            .collect();
        for n in &names {
            self.held.remove(n);
            self.fails.remove(n);
            self.gone.insert(n.clone(), why);
        }
        !names.is_empty()
    }

    /// Drops the keys kept `max_age_s` or longer ago; their names.
    pub fn expire(&mut self, now: u64, max_age_s: u64) -> Vec<String> {
        let old: Vec<String> = self
            .held
            .iter()
            .filter(|(_, h)| now.saturating_sub(h.since) >= max_age_s)
            .map(|(n, _)| n.clone())
            .collect();
        for n in &old {
            self.forget(Some(n), Why::Expired);
        }
        old
    }

    pub fn any(&self) -> bool {
        !self.held.is_empty()
    }
}

/// Seconds since boot, suspended time included (CLOCK_BOOTTIME).
pub fn boot_s() -> u64 {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Boottime);
    u64::try_from(t.tv_sec).unwrap_or(0)
}

/// Whether the held keys go before a sleep: always when the machine may
/// hibernate (the RAM, keys included, goes to disk; logind does not say
/// which sleep comes), else only with `forget_on_suspend`.
pub fn forget_before_sleep(forget_on_suspend: bool, may_hibernate: bool) -> bool {
    forget_on_suspend || may_hibernate
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Secret {
        Secret::text("key:a@x".into())
    }

    #[test]
    fn held_only_once_armed_and_copies_on_request() {
        let mut h = HeldKeys::default();
        assert!(!h.has("a"));
        assert_eq!(h.why("a"), Why::Restart);
        h.arm("a", key(), 100);
        assert!(h.has("a") && h.any());
        assert_eq!(h.key("a").unwrap().expose(), "key:a@x");
        assert!(h.key("b").is_none());
        assert_eq!(format!("{h:?}"), r#"HeldKeys(["a"])"#, "names only");
    }

    #[test]
    fn three_failed_fingers_drop_it_and_a_match_resets() {
        let mut h = HeldKeys::default();
        h.arm("a", key(), 0);
        assert_eq!(h.fail("a"), 2);
        h.matched("a");
        assert_eq!(h.tries_left("a"), 3);
        assert_eq!(h.fail("a"), 2);
        assert_eq!(h.fail("a"), 1);
        assert!(h.has("a"));
        assert_eq!(h.fail("a"), 0);
        assert!(!h.has("a"));
        assert_eq!(h.why("a"), Why::Tries);
        // A new interactive unlock keeps it again with full tries.
        h.arm("a", key(), 0);
        assert_eq!(h.tries_left("a"), 3);
        assert_eq!(h.why("a"), Why::Restart);
    }

    #[test]
    fn expires_and_forgets() {
        let mut h = HeldKeys::default();
        h.arm("a", key(), 0);
        h.arm("b", key(), 50);
        assert!(h.expire(99, 100).is_empty());
        assert_eq!(h.expire(100, 100), vec!["a".to_string()]);
        assert_eq!(h.why("a"), Why::Expired);
        assert!(h.has("b"));
        assert!(h.forget(None, Why::Sleep));
        assert!(!h.any());
        assert_eq!(h.why("b"), Why::Sleep);
        assert!(!h.forget(Some("b"), Why::Forgotten), "none left");
    }

    #[test]
    fn sleep_rule() {
        assert!(!forget_before_sleep(false, false), "kept across a suspend");
        assert!(forget_before_sleep(false, true), "a hibernate may come");
        assert!(forget_before_sleep(true, false));
    }

    #[test]
    fn boot_clock_runs() {
        assert!(boot_s() > 0);
    }
}
