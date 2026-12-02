//! The hashes of the secrets that opened each account (`Core::secret_hashes`):
//! what the security key's PIN (TW1) is compared with.

use super::Core;

impl Core {
    /// Keeps a secret's hash for an open account (see `secret_hashes`).
    pub fn remember_secret(&self, account: &str, hash: [u8; 16]) {
        let mut h = self.secret_hashes.lock().unwrap();
        let list = h.entry(account.to_string()).or_default();
        if !list.contains(&hash) {
            list.push(hash);
        }
    }

    /// Whether a PIN hash matches a secret of an open account; `None` when
    /// no open account has one known yet.
    pub fn secret_matches(&self, hash: &[u8; 16]) -> Option<bool> {
        let h = self.secret_hashes.lock().unwrap();
        let v = self.vault.lock().unwrap();
        let known: Vec<&[u8; 16]> = h
            .iter()
            .filter(|(a, _)| v.is_open(a))
            .flat_map(|(_, l)| l.iter())
            .collect();
        (!known.is_empty()).then(|| {
            known
                .iter()
                .any(|k| crate::secret::subtle_eq::ct_eq(*k, hash))
        })
    }
}
