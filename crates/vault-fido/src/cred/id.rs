//! Credential ids as Bitwarden stores them (`fido2Credentials[].credentialId`):
//! a GUID string whose 16 bytes (in textual order) are the id, or
//! `"b64." + base64url` for ids that are not 16 bytes (other authenticators).

use base64::Engine;
use base64::engine::general_purpose::{URL_SAFE_NO_PAD, URL_SAFE_NO_PAD_INDIFFERENT};

const B64_PREFIX: &str = "b64.";

/// The raw credential id for a stored id string; `None` if it is neither a
/// GUID nor `b64.<base64url>`.
pub fn credential_id_bytes(id: &str) -> Option<Vec<u8>> {
    if let Some(rest) = id.strip_prefix(B64_PREFIX) {
        return URL_SAFE_NO_PAD_INDIFFERENT.decode(rest).ok();
    }
    parse_guid(id).map(|b| b.to_vec())
}

/// The stored string for a raw credential id: 16 bytes as a lowercase GUID,
/// anything else as `b64.<base64url, no padding>`.
pub fn credential_id_string(bytes: &[u8]) -> String {
    match <[u8; 16]>::try_from(bytes) {
        Ok(b) => guid_string(&b),
        Err(_) => format!("{B64_PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes)),
    }
}

/// A fresh random version-4 GUID (the id of a new credential).
pub fn new_credential_id() -> [u8; 16] {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the OS random source failed");
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    b
}

/// `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`, lowercase.
pub fn guid_string(b: &[u8; 16]) -> String {
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn parse_guid(s: &str) -> Option<[u8; 16]> {
    let groups: Vec<&str> = s.split('-').collect();
    let lens: Vec<usize> = groups.iter().map(|g| g.len()).collect();
    if lens != [8, 4, 4, 4, 12] {
        return None;
    }
    let hex: String = groups.concat();
    let mut out = [0u8; 16];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_is_its_bytes_in_textual_order() {
        let id = "e46f1caf-352d-4ebf-bf4c-110caf109399";
        let bytes = credential_id_bytes(id).unwrap();
        assert_eq!(
            bytes,
            [
                0xe4, 0x6f, 0x1c, 0xaf, 0x35, 0x2d, 0x4e, 0xbf, 0xbf, 0x4c, 0x11, 0x0c, 0xaf, 0x10,
                0x93, 0x99
            ]
        );
        assert_eq!(credential_id_string(&bytes), id);
    }

    #[test]
    fn uppercase_guid_parses_and_comes_back_lowercase() {
        let bytes = credential_id_bytes("E46F1CAF-352D-4EBF-BF4C-110CAF109399").unwrap();
        assert_eq!(
            credential_id_string(&bytes),
            "e46f1caf-352d-4ebf-bf4c-110caf109399"
        );
    }

    #[test]
    fn other_lengths_use_b64() {
        let raw = vec![0xfb, 0xff, 0x00, 0x01, 0x02];
        let s = credential_id_string(&raw);
        assert_eq!(s, "b64.-_8AAQI");
        assert_eq!(credential_id_bytes(&s).unwrap(), raw);
        assert_eq!(credential_id_bytes("b64.-_8AAQI=").unwrap(), raw);
    }

    #[test]
    fn junk_is_none() {
        assert!(credential_id_bytes("not-a-guid").is_none());
        assert!(credential_id_bytes("e46f1caf-352d-4ebf-bf4c-110caf10939z").is_none());
        assert!(credential_id_bytes("b64.!!").is_none());
        assert!(credential_id_bytes("e46f1caf352d4ebfbf4c110caf109399").is_none());
    }

    #[test]
    fn new_ids_are_v4_guids() {
        let a = new_credential_id();
        assert_eq!(a[6] >> 4, 4);
        assert_eq!(a[8] >> 6, 0b10);
        assert_ne!(a, new_credential_id());
    }
}
