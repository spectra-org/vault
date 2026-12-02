//! Authenticator data (WebAuthn §6.1, CTAP 2.0 §6.1):
//! `rpIdHash(32) | flags(1) | signCount(4, BE) | [attestedCredentialData]`,
//! attested data = `aaguid(16) | credIdLen(2, BE) | credId | COSE_Key`.

use sha2::{Digest, Sha256};

use super::cose::CoseKey;
use crate::cbor;
use crate::ctap2::CtapError;

/// Flag bits.
pub mod flags {
    /// User present.
    pub const UP: u8 = 0x01;
    /// User verified.
    pub const UV: u8 = 0x04;
    /// Backup eligible.
    pub const BE: u8 = 0x08;
    /// Backed up.
    pub const BS: u8 = 0x10;
    /// Attested credential data included.
    pub const AT: u8 = 0x40;
}

/// What goes into attested credential data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attested {
    pub aaguid: [u8; 16],
    pub cred_id: Vec<u8>,
    pub public_key: CoseKey,
}

/// Authenticator data before encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthData {
    pub rp_id_hash: [u8; 32],
    /// Flags other than AT (AT follows `attested`).
    pub flags: u8,
    pub sign_count: u32,
    pub attested: Option<Attested>,
}

/// `sha256(rp_id)`.
pub fn rp_id_hash(rp_id: &str) -> [u8; 32] {
    Sha256::digest(rp_id.as_bytes()).into()
}

impl AuthData {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(37 + 18 + 16 + 77);
        out.extend_from_slice(&self.rp_id_hash);
        let at = if self.attested.is_some() {
            flags::AT
        } else {
            0
        };
        out.push((self.flags & !flags::AT) | at);
        out.extend_from_slice(&self.sign_count.to_be_bytes());
        if let Some(a) = &self.attested {
            out.extend_from_slice(&a.aaguid);
            out.extend_from_slice(&(a.cred_id.len() as u16).to_be_bytes());
            out.extend_from_slice(&a.cred_id);
            out.extend_from_slice(&a.public_key.to_bytes());
        }
        out
    }

    /// Parses authenticator data (no extensions); used by tests and by
    /// callers that want to inspect a reply.
    pub fn parse(bytes: &[u8]) -> Result<Self, CtapError> {
        let short = CtapError::InvalidLength;
        if bytes.len() < 37 {
            return Err(short);
        }
        let rp_id_hash = bytes[..32].try_into().expect("32 bytes");
        let flags = bytes[32];
        let sign_count = u32::from_be_bytes(bytes[33..37].try_into().expect("4 bytes"));
        let attested = if flags & flags::AT != 0 {
            let rest = &bytes[37..];
            if rest.len() < 18 {
                return Err(short);
            }
            let aaguid = rest[..16].try_into().expect("16 bytes");
            let len = u16::from_be_bytes([rest[16], rest[17]]) as usize;
            let cred_id = rest.get(18..18 + len).ok_or(short)?.to_vec();
            let key = cbor::decode(&rest[18 + len..])?;
            Some(Attested {
                aaguid,
                cred_id,
                public_key: CoseKey::from_value(&key)?,
            })
        } else if bytes.len() != 37 {
            return Err(short);
        } else {
            None
        };
        Ok(AuthData {
            rp_id_hash,
            flags: flags & !flags::AT,
            sign_count,
            attested,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rp_id_hash_is_sha256() {
        // sha256("example.com")
        assert_eq!(rp_id_hash("example.com")[..4], [0xa3, 0x79, 0xa6, 0xf6]);
    }

    #[test]
    fn assertion_layout() {
        let d = AuthData {
            rp_id_hash: [9; 32],
            flags: flags::UP | flags::UV,
            sign_count: 0x01020304,
            attested: None,
        };
        let b = d.to_bytes();
        assert_eq!(b.len(), 37);
        assert_eq!(b[32], 0x05);
        assert_eq!(&b[33..], &[1, 2, 3, 4]);
        assert_eq!(AuthData::parse(&b).unwrap(), d);
    }

    #[test]
    fn attested_layout_round_trips() {
        let d = AuthData {
            rp_id_hash: [1; 32],
            flags: flags::UP | flags::UV | flags::BE | flags::BS,
            sign_count: 0,
            attested: Some(Attested {
                aaguid: [0xaa; 16],
                cred_id: vec![5; 16],
                public_key: CoseKey {
                    x: [3; 32],
                    y: [4; 32],
                },
            }),
        };
        let b = d.to_bytes();
        assert_eq!(b[32], 0x5d);
        assert_eq!(&b[37..53], &[0xaa; 16]);
        assert_eq!(&b[53..55], &[0, 16]);
        assert_eq!(b.len(), 37 + 18 + 16 + 77);
        assert_eq!(AuthData::parse(&b).unwrap(), d);
    }

    #[test]
    fn short_data_is_refused() {
        assert_eq!(AuthData::parse(&[0; 36]), Err(CtapError::InvalidLength));
        let mut b = vec![0; 37];
        b[32] = flags::AT;
        assert_eq!(AuthData::parse(&b), Err(CtapError::InvalidLength));
    }
}
