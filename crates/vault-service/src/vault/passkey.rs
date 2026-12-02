//! Passkeys (105 phase 3) as the vault holds them, decrypted: Bitwarden's
//! `login.fido2Credentials` fields in plain form. The private key stays a
//! `Secret` (base64url PKCS#8, Bitwarden's `keyValue`).

use crate::secret::Secret;

#[derive(Debug)]
pub struct Passkey {
    /// As stored: a GUID string, or `b64.<base64url>` for other ids
    /// (`spectra_vault_fido::cred::credential_id_bytes`).
    pub credential_id: String,
    pub rp_id: String,
    pub rp_name: String,
    /// base64url, no padding (Bitwarden's B64Url); may be empty.
    pub user_handle: String,
    pub user_name: String,
    pub user_display_name: String,
    /// The sign counter; 0 means "not counted" and stays 0.
    pub counter: u32,
    pub discoverable: bool,
    /// base64url PKCS#8 DER of the P-256 private key.
    pub key_value: Secret,
    /// RFC 3339, as the server keeps it.
    pub creation_date: String,
}

impl Passkey {
    pub fn duplicate(&self) -> Self {
        Self {
            credential_id: self.credential_id.clone(),
            rp_id: self.rp_id.clone(),
            rp_name: self.rp_name.clone(),
            user_handle: self.user_handle.clone(),
            user_name: self.user_name.clone(),
            user_display_name: self.user_display_name.clone(),
            counter: self.counter,
            discoverable: self.discoverable,
            key_value: self.key_value.duplicate(),
            creation_date: self.creation_date.clone(),
        }
    }

    /// The raw credential id.
    pub fn id_bytes(&self) -> Option<Vec<u8>> {
        spectra_vault_fido::cred::credential_id_bytes(&self.credential_id)
    }
}

/// A passkey to write into the vault: a new one, or a stored one with its
/// counter advanced.
pub struct PasskeyWrite {
    /// The login to put it on (unscoped id); `None`: a new login item.
    pub item: Option<String>,
    pub passkey: Passkey,
    /// Drop the login's other passkeys (Bitwarden keeps one per login);
    /// false: replace only the one with the same credential id.
    pub replace_all: bool,
}

/// Whether an item URI's host belongs to `rp_id` (the host itself or a
/// subdomain; an RP id is a registrable suffix of the page's host).
pub fn host_matches(host: &str, rp_id: &str) -> bool {
    let (h, rp) = (host.to_ascii_lowercase(), rp_id.to_ascii_lowercase());
    !rp.is_empty() && (h == rp || h.ends_with(&format!(".{rp}")))
}

/// Now as RFC 3339 UTC (`2026-11-23T10:00:00.000Z`).
pub fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    rfc3339(secs)
}

pub fn rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00.000Z");
        assert_eq!(rfc3339(1_795_431_845), "2026-11-23T11:04:05.000Z");
    }

    #[test]
    fn hosts() {
        assert!(host_matches("login.example.org", "example.org"));
        assert!(host_matches("Example.org", "example.org"));
        assert!(!host_matches("badexample.org", "example.org"));
        assert!(!host_matches("example.org", ""));
    }
}
