//! authenticatorClientPIN (0x06) requests and replies (CTAP 2.1 §6.5).

use ciborium::value::Value;

use crate::cbor::{self, Map, as_bytes, as_int, as_text, int};
use crate::ctap2::CtapError;

/// Sub-commands.
pub mod sub {
    pub const GET_PIN_RETRIES: i64 = 0x01;
    pub const GET_KEY_AGREEMENT: i64 = 0x02;
    pub const SET_PIN: i64 = 0x03;
    pub const CHANGE_PIN: i64 = 0x04;
    pub const GET_PIN_TOKEN: i64 = 0x05;
    pub const GET_UV_TOKEN: i64 = 0x06;
    pub const GET_UV_RETRIES: i64 = 0x07;
    pub const GET_PIN_TOKEN_WITH_PERMISSIONS: i64 = 0x09;
}

/// A clientPIN request. Debug prints the sub-command only.
#[derive(Clone, PartialEq, Eq)]
pub struct ClientPin {
    pub protocol: Option<i64>,
    pub sub_command: i64,
    /// The platform's COSE key, as canonical CBOR.
    pub key_agreement: Option<Vec<u8>>,
    pub pin_auth: Option<Vec<u8>>,
    pub pin_hash_enc: Option<Vec<u8>>,
    pub permissions: Option<i64>,
    pub rp_id: Option<String>,
}

impl std::fmt::Debug for ClientPin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "ClientPin {{ sub_command: {}, protocol: {:?} }}",
            self.sub_command, self.protocol
        )
    }
}

impl ClientPin {
    pub fn parse(params: &Value) -> Result<Self, CtapError> {
        let m = Map::of(params)?;
        let bytes = |k| -> Result<Option<Vec<u8>>, CtapError> {
            m.int_key(k)
                .map(|v| as_bytes(v).map(<[u8]>::to_vec))
                .transpose()
        };
        Ok(ClientPin {
            protocol: m.int_key(1).map(as_int).transpose()?,
            sub_command: as_int(m.int_key(2).ok_or(CtapError::MissingParameter)?)?,
            key_agreement: m.int_key(3).map(cbor::encode),
            pin_auth: bytes(4)?,
            pin_hash_enc: bytes(6)?,
            permissions: m.int_key(9).map(as_int).transpose()?,
            rp_id: m
                .int_key(0x0A)
                .map(|v| as_text(v).map(str::to_owned))
                .transpose()?,
        })
    }
}

fn ok(v: Value) -> Vec<u8> {
    let mut out = vec![0x00];
    out.extend(cbor::encode(&v));
    out
}

/// `{3: retries}`.
pub fn retries_reply(retries: u8) -> Vec<u8> {
    ok(Value::Map(vec![(int(3), int(i64::from(retries)))]))
}

/// `{1: keyAgreement}`.
pub fn key_agreement_reply(cose: Value) -> Vec<u8> {
    ok(Value::Map(vec![(int(1), cose)]))
}

/// `{2: pinUvAuthToken (encrypted)}`.
pub fn token_reply(encrypted: Vec<u8>) -> Vec<u8> {
    ok(Value::Map(vec![(int(2), Value::Bytes(encrypted))]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cbor::text;

    #[test]
    fn parses_and_hides_fields_in_debug() {
        let v = Value::Map(vec![
            (int(1), int(2)),
            (int(2), int(sub::GET_PIN_TOKEN)),
            (int(3), Value::Map(vec![])),
            (int(6), Value::Bytes(vec![9; 32])),
            (int(0x0A), text("example.org")),
        ]);
        let r = ClientPin::parse(&v).unwrap();
        assert_eq!((r.protocol, r.sub_command), (Some(2), 5));
        assert_eq!(r.pin_hash_enc.as_deref(), Some(&[9u8; 32][..]));
        assert_eq!(r.rp_id.as_deref(), Some("example.org"));
        let d = format!("{r:?}");
        assert!(!d.contains("9, 9") && d.contains("sub_command: 5"), "{d}");
        assert_eq!(
            ClientPin::parse(&Value::Map(vec![])),
            Err(CtapError::MissingParameter)
        );
    }

    #[test]
    fn replies() {
        assert_eq!(retries_reply(8), vec![0, 0xa1, 0x03, 0x08]);
        assert_eq!(token_reply(vec![1])[..4], [0, 0xa1, 0x02, 0x41]);
    }
}
