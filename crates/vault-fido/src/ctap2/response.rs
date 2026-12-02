//! Response builders (CTAP 2.0 §5.1, §5.2, §5.4). Each returns the whole reply:
//! status 0x00 followed by canonical CBOR.

use ciborium::value::Value;

use crate::cbor::{self, int, text};

/// Our AAGUID: a random v4 UUID made once for Spectra
/// (e46f1caf-352d-4ebf-bf4c-110caf109399). Never another vendor's.
pub const AAGUID: [u8; 16] = [
    0xe4, 0x6f, 0x1c, 0xaf, 0x35, 0x2d, 0x4e, 0xbf, 0xbf, 0x4c, 0x11, 0x0c, 0xaf, 0x10, 0x93, 0x99,
];

/// The maxMsgSize we announce.
pub const MAX_MSG_SIZE: i64 = 1200;

fn ok(value: &Value) -> Vec<u8> {
    let mut out = vec![0x00];
    out.extend(cbor::encode(value));
    out
}

/// The success reply with no data (e.g. authenticatorSelection).
pub fn empty_ok() -> Vec<u8> {
    vec![0x00]
}

/// authenticatorGetInfo: FIDO_2_0, no extensions, built-in UV, discoverable
/// credentials, ES256 only, USB.
pub fn get_info() -> Vec<u8> {
    let options = Value::Map(vec![
        (text("rk"), Value::Bool(true)),
        (text("up"), Value::Bool(true)),
        (text("uv"), Value::Bool(true)),
        (text("plat"), Value::Bool(false)),
        // TW1: a PIN is set (the vault's own); credential listing, read-only.
        (text("clientPin"), Value::Bool(true)),
        (text("credMgmt"), Value::Bool(true)),
        (text("credentialMgmtPreview"), Value::Bool(true)),
    ]);
    let es256 = Value::Map(vec![
        (text("type"), text("public-key")),
        (text("alg"), int(-7)),
    ]);
    ok(&Value::Map(vec![
        (int(0x01), Value::Array(vec![text("FIDO_2_0")])),
        (int(0x02), Value::Array(vec![])),
        (int(0x03), Value::Bytes(AAGUID.to_vec())),
        (int(0x04), options),
        (int(0x05), int(MAX_MSG_SIZE)),
        (int(0x06), Value::Array(vec![int(2), int(1)])),
        (int(0x09), Value::Array(vec![text("usb")])),
        (int(0x0A), Value::Array(vec![es256])),
    ]))
}

/// makeCredential with "packed" self-attestation (no certificate; `sig`
/// is ES256 by the new credential's own key over authData || cdh). Not
/// "none": libfido2's tools cannot write a "none" credential out, and
/// clients turn self-attestation into "none" when the RP asked for none.
pub fn make_credential(auth_data: &[u8], sig: &[u8]) -> Vec<u8> {
    ok(&Value::Map(vec![
        (int(1), text("packed")),
        (int(2), Value::Bytes(auth_data.to_vec())),
        (
            int(3),
            Value::Map(vec![
                (text("alg"), int(super::ES256)),
                (text("sig"), Value::Bytes(sig.to_vec())),
            ]),
        ),
    ]))
}

/// The user fields of an assertion: `id` alone, or with name/displayName.
pub struct AssertionUser<'a> {
    pub id: &'a [u8],
    pub name: Option<&'a str>,
    pub display_name: Option<&'a str>,
}

/// getAssertion. numberOfCredentials is never sent (one credential per reply).
pub fn get_assertion(
    cred_id: &[u8],
    auth_data: &[u8],
    signature: &[u8],
    user: Option<AssertionUser>,
) -> Vec<u8> {
    let cred = Value::Map(vec![
        (text("id"), Value::Bytes(cred_id.to_vec())),
        (text("type"), text("public-key")),
    ]);
    let mut entries = vec![
        (int(1), cred),
        (int(2), Value::Bytes(auth_data.to_vec())),
        (int(3), Value::Bytes(signature.to_vec())),
    ];
    if let Some(u) = user {
        let mut m = vec![(text("id"), Value::Bytes(u.id.to_vec()))];
        if let Some(n) = u.name {
            m.push((text("name"), text(n)));
        }
        if let Some(d) = u.display_name {
            m.push((text("displayName"), text(d)));
        }
        entries.push((int(4), Value::Map(m)));
    }
    ok(&Value::Map(entries))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cbor::{Map, as_array, as_bytes, as_int, as_text};

    #[test]
    fn get_info_fields() {
        let r = get_info();
        assert_eq!(r[0], 0);
        // map(8), key 1, array(1), "FIDO_2_0"
        assert_eq!(&r[1..5], &[0xa8, 0x01, 0x81, 0x68]);
        let v = cbor::decode(&r[1..]).unwrap();
        let m = Map::of(&v).unwrap();
        assert_eq!(as_bytes(m.int_key(3).unwrap()).unwrap(), &AAGUID);
        assert_eq!(as_int(m.int_key(5).unwrap()).unwrap(), 1200);
        assert!(as_array(m.int_key(2).unwrap()).unwrap().is_empty());
        assert_eq!(as_array(m.int_key(6).unwrap()).unwrap(), &[int(2), int(1)]);
        let opts = Map::of(m.int_key(4).unwrap()).unwrap();
        assert_eq!(opts.text_key("plat"), Some(&Value::Bool(false)));
        assert_eq!(opts.text_key("uv"), Some(&Value::Bool(true)));
        // Canonical: by length, then bytes.
        let Value::Map(entries) = m.int_key(4).unwrap() else {
            panic!()
        };
        let keys: Vec<_> = entries.iter().map(|(k, _)| as_text(k).unwrap()).collect();
        assert_eq!(
            keys,
            [
                "rk",
                "up",
                "uv",
                "plat",
                "credMgmt",
                "clientPin",
                "credentialMgmtPreview"
            ]
        );
    }

    #[test]
    fn aaguid_is_ours_and_v4() {
        assert_eq!(
            crate::cred::guid_string(&AAGUID),
            "e46f1caf-352d-4ebf-bf4c-110caf109399"
        );
        assert_eq!(AAGUID[6] >> 4, 4);
    }

    #[test]
    fn make_credential_layout() {
        let r = make_credential(&[1, 2, 3], &[9, 9]);
        let mut want = vec![0x00, 0xa3, 0x01, 0x66];
        want.extend_from_slice(b"packed");
        want.extend_from_slice(&[0x02, 0x43, 1, 2, 3, 0x03, 0xa2, 0x63]);
        want.extend_from_slice(b"alg");
        want.extend_from_slice(&[0x26, 0x63]);
        want.extend_from_slice(b"sig");
        want.extend_from_slice(&[0x42, 9, 9]);
        assert_eq!(r, want);
    }

    #[test]
    fn assertion_with_and_without_user() {
        let r = get_assertion(&[5; 16], &[0; 37], &[1, 2], None);
        let v = cbor::decode(&r[1..]).unwrap();
        let m = Map::of(&v).unwrap();
        assert!(m.int_key(4).is_none() && m.int_key(5).is_none());
        let cred = Map::of(m.int_key(1).unwrap()).unwrap();
        assert_eq!(
            as_text(cred.text_key("type").unwrap()).unwrap(),
            "public-key"
        );
        let user = AssertionUser {
            id: &[9],
            name: Some("jo"),
            display_name: None,
        };
        let r = get_assertion(&[5; 16], &[0; 37], &[1, 2], Some(user));
        let v = cbor::decode(&r[1..]).unwrap();
        let u = Map::of(Map::of(&v).unwrap().int_key(4).unwrap()).unwrap();
        assert_eq!(as_bytes(u.text_key("id").unwrap()).unwrap(), &[9]);
        assert_eq!(as_text(u.text_key("name").unwrap()).unwrap(), "jo");
        assert!(u.text_key("displayName").is_none());
    }
}
