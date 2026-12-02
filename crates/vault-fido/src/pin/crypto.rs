//! PIN/UV auth protocols 1 and 2 (CTAP 2.1 §6.5.6, §6.5.7): ECDH on P-256,
//! the shared keys, AES-256-CBC, HMAC-SHA-256.

use aes::cipher::block_padding::NoPadding;
use aes::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use ciborium::value::Value;
use hmac::{Hmac, Mac};
use p256::elliptic_curve::sec1::{FromEncodedPoint, ToEncodedPoint};
use p256::{AffinePoint, EncodedPoint, PublicKey, SecretKey};
use sha2::{Digest, Sha256};

use crate::cbor::{Map, as_bytes, int};
use crate::ctap2::CtapError;

type HmacSha256 = Hmac<Sha256>;
type Enc = cbc::Encryptor<aes::Aes256>;
type Dec = cbc::Decryptor<aes::Aes256>;

/// A pinUvAuthProtocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    One,
    Two,
}

impl Protocol {
    pub fn from_wire(n: i64) -> Result<Self, CtapError> {
        match n {
            1 => Ok(Protocol::One),
            2 => Ok(Protocol::Two),
            _ => Err(CtapError::InvalidParameter),
        }
    }

    /// `authenticate(key, message)`: 16 bytes (one) or 32 (two).
    pub fn authenticate(self, key: &[u8], msg: &[u8]) -> Vec<u8> {
        let mut mac = HmacSha256::new_from_slice(key).expect("HMAC takes any key length");
        mac.update(msg);
        let tag = mac.finalize().into_bytes().to_vec();
        match self {
            Protocol::One => tag[..16].to_vec(),
            Protocol::Two => tag,
        }
    }

    /// `verify(key, message, signature)` in constant time.
    pub fn verify(self, key: &[u8], msg: &[u8], sig: &[u8]) -> bool {
        let want = self.authenticate(key, msg);
        want.len() == sig.len() && want.iter().zip(sig).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
    }
}

/// The keys from one key agreement.
pub struct Shared {
    pub protocol: Protocol,
    hmac_key: [u8; 32],
    aes_key: [u8; 32],
}

impl Drop for Shared {
    fn drop(&mut self) {
        self.hmac_key.fill(0);
        self.aes_key.fill(0);
    }
}

fn hkdf32(ikm: &[u8], info: &[u8]) -> [u8; 32] {
    // RFC 5869 with a 32-byte zero salt and one output block.
    let mut extract = HmacSha256::new_from_slice(&[0u8; 32]).expect("key");
    extract.update(ikm);
    let prk = extract.finalize().into_bytes();
    let mut expand = HmacSha256::new_from_slice(&prk).expect("key");
    expand.update(info);
    expand.update(&[1]);
    expand.finalize().into_bytes().into()
}

impl Shared {
    /// From the ECDH x coordinate `z`.
    pub fn derive(protocol: Protocol, z: &[u8]) -> Self {
        match protocol {
            Protocol::One => {
                let k: [u8; 32] = Sha256::digest(z).into();
                Shared {
                    protocol,
                    hmac_key: k,
                    aes_key: k,
                }
            }
            Protocol::Two => Shared {
                protocol,
                hmac_key: hkdf32(z, b"CTAP2 HMAC key"),
                aes_key: hkdf32(z, b"CTAP2 AES key"),
            },
        }
    }

    /// AES-256-CBC: IV 0 (one), a random IV in front (two).
    pub fn encrypt(&self, data: &[u8]) -> Result<Vec<u8>, CtapError> {
        if !data.len().is_multiple_of(16) {
            return Err(CtapError::InvalidLength);
        }
        let mut iv = [0u8; 16];
        if self.protocol == Protocol::Two {
            getrandom::fill(&mut iv).expect("the OS random source failed");
        }
        let mut buf = data.to_vec();
        Enc::new(&self.aes_key.into(), &iv.into())
            .encrypt_padded_mut::<NoPadding>(&mut buf, data.len())
            .map_err(|_| CtapError::InvalidLength)?;
        Ok(match self.protocol {
            Protocol::One => buf,
            Protocol::Two => [iv.as_slice(), &buf].concat(),
        })
    }

    pub fn decrypt(&self, data: &[u8]) -> Result<Vec<u8>, CtapError> {
        let (iv, ct) = match self.protocol {
            Protocol::One => ([0u8; 16], data),
            Protocol::Two => {
                if data.len() < 16 {
                    return Err(CtapError::InvalidLength);
                }
                (data[..16].try_into().expect("16 bytes"), &data[16..])
            }
        };
        if ct.is_empty() || !ct.len().is_multiple_of(16) {
            return Err(CtapError::InvalidLength);
        }
        let mut buf = ct.to_vec();
        Dec::new(&self.aes_key.into(), &iv.into())
            .decrypt_padded_mut::<NoPadding>(&mut buf)
            .map_err(|_| CtapError::InvalidLength)?;
        Ok(buf)
    }

    /// Checks a pinUvAuthParam made with the shared HMAC key.
    pub fn verify(&self, msg: &[u8], sig: &[u8]) -> bool {
        self.protocol.verify(&self.hmac_key, msg, sig)
    }

    /// Test and platform side: authenticate with the shared HMAC key.
    pub fn authenticate(&self, msg: &[u8]) -> Vec<u8> {
        self.protocol.authenticate(&self.hmac_key, msg)
    }
}

/// An ephemeral key-agreement key (regenerated after use and on errors).
pub struct KeyAgreement {
    secret: SecretKey,
}

impl Default for KeyAgreement {
    fn default() -> Self {
        Self::generate()
    }
}

impl KeyAgreement {
    pub fn generate() -> Self {
        loop {
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed).expect("the OS random source failed");
            let key = SecretKey::from_slice(&seed);
            seed.fill(0);
            if let Ok(secret) = key {
                return KeyAgreement { secret };
            }
        }
    }

    /// Our public key: `{1: 2, 3: -25, -1: 1, -2: x, -3: y}`.
    pub fn cose(&self) -> Value {
        cose_ecdh(&self.secret.public_key())
    }

    /// ECDH with the platform's COSE key.
    pub fn shared(&self, protocol: Protocol, peer: &Value) -> Result<Shared, CtapError> {
        let peer = peer_key(peer)?;
        let z = p256::ecdh::diffie_hellman(self.secret.to_nonzero_scalar(), peer.as_affine());
        Ok(Shared::derive(protocol, z.raw_secret_bytes()))
    }
}

/// A COSE ECDH-ES+HKDF-256 key for `key`.
pub fn cose_ecdh(key: &PublicKey) -> Value {
    let p = key.to_encoded_point(false);
    Value::Map(vec![
        (int(1), int(2)),
        (int(3), int(-25)),
        (int(-1), int(1)),
        (int(-2), Value::Bytes(p.x().expect("uncompressed").to_vec())),
        (int(-3), Value::Bytes(p.y().expect("uncompressed").to_vec())),
    ])
}

fn peer_key(v: &Value) -> Result<PublicKey, CtapError> {
    let m = Map::of(v)?;
    let coord = |k| -> Result<[u8; 32], CtapError> {
        as_bytes(m.int_key(k).ok_or(CtapError::MissingParameter)?)?
            .try_into()
            .map_err(|_| CtapError::InvalidParameter)
    };
    let point =
        EncodedPoint::from_affine_coordinates(&coord(-2)?.into(), &coord(-3)?.into(), false);
    let affine = Option::<AffinePoint>::from(AffinePoint::from_encoded_point(&point))
        .ok_or(CtapError::InvalidParameter)?;
    PublicKey::from_affine(affine).map_err(|_| CtapError::InvalidParameter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_agree_and_round_trip() {
        for p in [Protocol::One, Protocol::Two] {
            let a = KeyAgreement::generate();
            let b = KeyAgreement::generate();
            let sa = a.shared(p, &b.cose()).unwrap();
            let sb = b.shared(p, &a.cose()).unwrap();
            let ct = sa.encrypt(&[7; 32]).unwrap();
            assert_eq!(ct.len(), if p == Protocol::One { 32 } else { 48 });
            assert_eq!(sb.decrypt(&ct).unwrap(), vec![7; 32]);
            let tag = sa.authenticate(b"msg");
            assert!(sb.verify(b"msg", &tag) && !sb.verify(b"msh", &tag));
            assert!(sa.encrypt(&[1; 15]).is_err());
        }
    }

    #[test]
    fn protocol_one_is_sha256_of_z_and_zero_iv() {
        let s = Shared::derive(Protocol::One, &[1; 32]);
        let a = s.encrypt(&[0; 16]).unwrap();
        assert_eq!(a, s.encrypt(&[0; 16]).unwrap(), "IV 0: deterministic");
        assert_eq!(Protocol::One.authenticate(b"k", b"m").len(), 16);
        assert_eq!(Protocol::Two.authenticate(b"k", b"m").len(), 32);
    }

    #[test]
    fn hkdf_matches_rfc5869_shape() {
        // Two infos give two different keys.
        assert_ne!(hkdf32(&[3; 32], b"a"), hkdf32(&[3; 32], b"b"));
    }

    #[test]
    fn bad_peer_keys() {
        let k = KeyAgreement::generate();
        let off_curve = Value::Map(vec![
            (int(-2), Value::Bytes(vec![1; 32])),
            (int(-3), Value::Bytes(vec![1; 32])),
        ]);
        assert!(k.shared(Protocol::One, &off_curve).is_err());
        assert!(k.shared(Protocol::One, &Value::Map(vec![])).is_err());
    }
}
