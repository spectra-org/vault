//! authenticatorCredentialManagement (0x0A, and 0x41 for the 2.1 preview;
//! CTAP 2.1 §6.8): listing the discoverable credentials, read-only (the
//! vault owns them: delete and update are refused).

use ciborium::value::Value;

use crate::cbor::{self, Map, as_bytes, as_int, int, text};
use crate::cred::{CoseKey, rp_id_hash};
use crate::ctap2::CtapError;

/// Sub-commands.
pub mod sub {
    pub const GET_CREDS_METADATA: i64 = 0x01;
    pub const ENUMERATE_RPS_BEGIN: i64 = 0x02;
    pub const ENUMERATE_RPS_NEXT: i64 = 0x03;
    pub const ENUMERATE_CREDENTIALS_BEGIN: i64 = 0x04;
    pub const ENUMERATE_CREDENTIALS_NEXT: i64 = 0x05;
    pub const DELETE_CREDENTIAL: i64 = 0x06;
    pub const UPDATE_USER_INFORMATION: i64 = 0x07;
}

/// How many more we claim room for (the vault has no real limit).
pub const MAX_REMAINING: i64 = 100;

/// A credentialManagement request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredMgmt {
    pub sub_command: i64,
    /// subCommandParams as canonical CBOR (what pinUvAuthParam covers).
    pub params: Option<Vec<u8>>,
    pub protocol: Option<i64>,
    pub pin_auth: Option<Vec<u8>>,
}

impl CredMgmt {
    pub fn parse(params: &Value) -> Result<Self, CtapError> {
        let m = Map::of(params)?;
        Ok(CredMgmt {
            sub_command: as_int(m.int_key(1).ok_or(CtapError::MissingParameter)?)?,
            params: m.int_key(2).map(cbor::encode),
            protocol: m.int_key(3).map(as_int).transpose()?,
            pin_auth: m
                .int_key(4)
                .map(|v| as_bytes(v).map(<[u8]>::to_vec))
                .transpose()?,
        })
    }

    /// Whether this sub-command needs a pinUvAuthParam (the "next" ones
    /// continue an authenticated enumeration).
    pub fn needs_auth(&self) -> bool {
        !matches!(
            self.sub_command,
            sub::ENUMERATE_RPS_NEXT | sub::ENUMERATE_CREDENTIALS_NEXT
        )
    }

    /// What pinUvAuthParam authenticates: `subCommand || subCommandParams`.
    pub fn auth_message(&self) -> Vec<u8> {
        let mut msg = vec![self.sub_command as u8];
        if let Some(p) = &self.params {
            msg.extend_from_slice(p);
        }
        msg
    }

    /// enumerateCredentialsBegin's rpIDHash.
    pub fn rp_id_hash(&self) -> Result<[u8; 32], CtapError> {
        let p = cbor::decode(self.params.as_ref().ok_or(CtapError::MissingParameter)?)?;
        let m = Map::of(&p)?;
        as_bytes(m.int_key(1).ok_or(CtapError::MissingParameter)?)?
            .try_into()
            .map_err(|_| CtapError::InvalidParameter)
    }
}

/// One discoverable credential as listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RkCred {
    pub rp_id: String,
    pub cred_id: Vec<u8>,
    pub user_id: Vec<u8>,
    pub user_name: Option<String>,
    pub display_name: Option<String>,
    pub public_key: CoseKey,
}

/// The RP ids of `creds`, each once, in first-seen order.
pub fn rp_ids(creds: &[RkCred]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in creds {
        if !out.iter().any(|r| r.eq_ignore_ascii_case(&c.rp_id)) {
            out.push(c.rp_id.clone());
        }
    }
    out
}

/// The credentials of the RP with this hash.
pub fn for_rp_hash(creds: &[RkCred], hash: &[u8; 32]) -> Vec<RkCred> {
    creds
        .iter()
        .filter(|c| &rp_id_hash(&c.rp_id) == hash)
        .cloned()
        .collect()
}

fn ok(v: Value) -> Vec<u8> {
    let mut out = vec![0x00];
    out.extend(cbor::encode(&v));
    out
}

/// getCredsMetadata.
pub fn metadata_reply(count: usize) -> Vec<u8> {
    ok(Value::Map(vec![
        (int(1), int(count as i64)),
        (int(2), int(MAX_REMAINING)),
    ]))
}

/// enumerateRPs(Begin|GetNextRP); `total` only on Begin.
pub fn rp_reply(rp_id: &str, total: Option<usize>) -> Vec<u8> {
    let mut m = vec![
        (int(3), Value::Map(vec![(text("id"), text(rp_id))])),
        (int(4), Value::Bytes(rp_id_hash(rp_id).to_vec())),
    ];
    if let Some(t) = total {
        m.push((int(5), int(t as i64)));
    }
    ok(Value::Map(m))
}

/// enumerateCredentials(Begin|GetNextCredential); `total` only on Begin.
pub fn cred_reply(c: &RkCred, total: Option<usize>) -> Vec<u8> {
    let mut user = vec![(text("id"), Value::Bytes(c.user_id.clone()))];
    if let Some(n) = &c.user_name {
        user.push((text("name"), text(n)));
    }
    if let Some(d) = &c.display_name {
        user.push((text("displayName"), text(d)));
    }
    let mut m = vec![
        (int(6), Value::Map(user)),
        (
            int(7),
            Value::Map(vec![
                (text("id"), Value::Bytes(c.cred_id.clone())),
                (text("type"), text("public-key")),
            ]),
        ),
        (int(8), c.public_key.to_value()),
    ];
    if let Some(t) = total {
        m.push((int(9), int(t as i64)));
    }
    // credProtect: userVerificationOptional.
    m.push((int(0x0A), int(1)));
    ok(Value::Map(m))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cred(rp: &str, id: u8) -> RkCred {
        RkCred {
            rp_id: rp.into(),
            cred_id: vec![id; 16],
            user_id: vec![id; 8],
            user_name: Some("u".into()),
            display_name: None,
            public_key: CoseKey {
                x: [1; 32],
                y: [2; 32],
            },
        }
    }

    #[test]
    fn auth_message_and_hash() {
        let r = CredMgmt::parse(&Value::Map(vec![
            (int(1), int(4)),
            (
                int(2),
                Value::Map(vec![(int(1), Value::Bytes(rp_id_hash("a.b").to_vec()))]),
            ),
            (int(3), int(1)),
            (int(4), Value::Bytes(vec![0; 16])),
        ]))
        .unwrap();
        let msg = r.auth_message();
        assert_eq!(msg[..4], [0x04, 0xa1, 0x01, 0x58]);
        assert_eq!(r.rp_id_hash().unwrap(), rp_id_hash("a.b"));
        assert!(r.needs_auth());
        let next = CredMgmt::parse(&Value::Map(vec![(int(1), int(5))])).unwrap();
        assert!(!next.needs_auth());
        assert_eq!(next.auth_message(), vec![5]);
    }

    #[test]
    fn grouping_and_replies() {
        let all = [cred("a.b", 1), cred("A.b", 2), cred("c.d", 3)];
        assert_eq!(rp_ids(&all), ["a.b", "c.d"]);
        assert_eq!(for_rp_hash(&all, &rp_id_hash("c.d")).len(), 1);
        let r = rp_reply("a.b", Some(2));
        let v = cbor::decode(&r[1..]).unwrap();
        assert_eq!(as_int(Map::of(&v).unwrap().int_key(5).unwrap()).unwrap(), 2);
        let r = cred_reply(&all[0], None);
        let v = cbor::decode(&r[1..]).unwrap();
        let m = Map::of(&v).unwrap();
        assert!(m.int_key(9).is_none());
        let u = Map::of(m.int_key(6).unwrap()).unwrap();
        assert_eq!(as_bytes(u.text_key("id").unwrap()).unwrap(), &[1; 8]);
        assert_eq!(metadata_reply(3)[..4], [0, 0xa2, 0x01, 0x03]);
    }
}
