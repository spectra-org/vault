//! COSE_Key for an EC2 P-256 ES256 public key (RFC 8152 §13.1, CTAP 2.0 §6.5.6):
//! `{1: 2, 3: -7, -1: 1, -2: x, -3: y}`.

use ciborium::value::Value;
use p256::EncodedPoint;
use p256::ecdsa::VerifyingKey;

use crate::cbor::{self, Map, as_bytes, as_int, int};
use crate::ctap2::CtapError;

/// An uncompressed P-256 public key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoseKey {
    pub x: [u8; 32],
    pub y: [u8; 32],
}

impl CoseKey {
    pub fn from_verifying_key(key: &VerifyingKey) -> Self {
        let point = key.to_encoded_point(false);
        let mut x = [0u8; 32];
        let mut y = [0u8; 32];
        x.copy_from_slice(point.x().expect("uncompressed point"));
        y.copy_from_slice(point.y().expect("uncompressed point"));
        CoseKey { x, y }
    }

    /// The key as a p256 verifier; `None` if the point is not on the curve.
    pub fn verifying_key(&self) -> Option<VerifyingKey> {
        let point = EncodedPoint::from_affine_coordinates(&self.x.into(), &self.y.into(), false);
        VerifyingKey::from_encoded_point(&point).ok()
    }

    pub fn to_value(&self) -> Value {
        Value::Map(vec![
            (int(1), int(2)),
            (int(3), int(-7)),
            (int(-1), int(1)),
            (int(-2), Value::Bytes(self.x.to_vec())),
            (int(-3), Value::Bytes(self.y.to_vec())),
        ])
    }

    /// Canonical CBOR bytes (77 bytes).
    pub fn to_bytes(&self) -> Vec<u8> {
        cbor::encode(&self.to_value())
    }

    /// Parses an EC2/ES256/P-256 COSE key.
    pub fn from_value(value: &Value) -> Result<Self, CtapError> {
        let m = Map::of(value)?;
        let field = |k| m.int_key(k).ok_or(CtapError::MissingParameter);
        if as_int(field(1)?)? != 2 || as_int(field(3)?)? != -7 || as_int(field(-1)?)? != 1 {
            return Err(CtapError::UnsupportedAlgorithm);
        }
        let coord = |k| -> Result<[u8; 32], CtapError> {
            as_bytes(field(k)?)?
                .try_into()
                .map_err(|_| CtapError::InvalidParameter)
        };
        Ok(CoseKey {
            x: coord(-2)?,
            y: coord(-3)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_layout() {
        let key = CoseKey {
            x: [0x11; 32],
            y: [0x22; 32],
        };
        let b = key.to_bytes();
        assert_eq!(b.len(), 77);
        assert_eq!(
            &b[..10],
            &[0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20]
        );
        assert_eq!(&b[10..42], &[0x11; 32]);
        assert_eq!(&b[42..45], &[0x22, 0x58, 0x20]);
        assert_eq!(&b[45..], &[0x22; 32]);
        assert_eq!(
            CoseKey::from_value(&cbor::decode(&b).unwrap()).unwrap(),
            key
        );
    }

    #[test]
    fn other_algorithms_are_refused() {
        let v = Value::Map(vec![(int(1), int(1)), (int(3), int(-8)), (int(-1), int(6))]);
        assert_eq!(
            CoseKey::from_value(&v),
            Err(CtapError::UnsupportedAlgorithm)
        );
    }
}
