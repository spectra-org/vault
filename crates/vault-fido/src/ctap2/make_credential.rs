//! authenticatorMakeCredential (0x01) request (CTAP 2.0 §5.1).

use super::CtapError;
use super::entity::{
    RpEntity, UserEntity, algorithms, client_data_hash, descriptor_ids, options, pin_auth,
    required, rp, user,
};
use crate::cbor::{Map, as_int};

/// ES256, the only algorithm this authenticator makes keys for.
pub const ES256: i64 = -7;

/// A parsed makeCredential request. Extensions are ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MakeCredential {
    pub client_data_hash: Vec<u8>,
    pub rp: RpEntity,
    pub user: UserEntity,
    /// pubKeyCredParams algorithms of type "public-key", in the RP's order.
    pub algorithms: Vec<i64>,
    /// excludeList credential ids.
    pub exclude_list: Vec<Vec<u8>>,
    /// options.rk: the RP wants a discoverable credential.
    pub rk: bool,
    /// options.uv: the RP wants user verification.
    pub uv: bool,
    pub pin_auth: Option<Vec<u8>>,
    pub pin_protocol: Option<i64>,
}

impl MakeCredential {
    pub fn parse(params: &ciborium::value::Value) -> Result<Self, CtapError> {
        let m = Map::of(params)?;
        let (mut rk, mut uv) = (false, false);
        if let Some(o) = m.int_key(7) {
            let [o_rk, o_up, o_uv] = options(o)?;
            // CTAP 2.1 §6.1.2 step 5: "up" false is invalid here.
            if o_up == Some(false) {
                return Err(CtapError::InvalidOption);
            }
            rk = o_rk.unwrap_or(false);
            uv = o_uv.unwrap_or(false);
        }
        Ok(MakeCredential {
            client_data_hash: client_data_hash(m.int_key(1))?,
            rp: rp(required(m.int_key(2))?)?,
            user: user(required(m.int_key(3))?)?,
            algorithms: algorithms(required(m.int_key(4))?)?,
            exclude_list: m
                .int_key(5)
                .map(descriptor_ids)
                .transpose()?
                .unwrap_or_default(),
            rk,
            uv,
            pin_auth: pin_auth(m.int_key(8))?,
            pin_protocol: m.int_key(9).map(as_int).transpose()?,
        })
    }

    /// A zero-length pinAuth: the platform's "touch the key you want to use"
    /// probe (CTAP 2.0 §5.1 step 1). After user presence, answer
    /// `PinNotSet` (we have no PIN); without presence, `OperationDenied`.
    pub fn is_selection_probe(&self) -> bool {
        self.pin_auth.as_deref().is_some_and(<[u8]>::is_empty)
    }

    /// Whether ES256 is among the requested algorithms.
    pub fn wants_es256(&self) -> bool {
        self.algorithms.contains(&ES256)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cbor::{int, text};
    use ciborium::value::Value;

    pub(crate) fn sample(extra: Vec<(Value, Value)>) -> Value {
        let mut entries = vec![
            (int(1), Value::Bytes(vec![0x11; 32])),
            (
                int(2),
                Value::Map(vec![
                    (text("id"), text("example.com")),
                    (text("name"), text("Ex")),
                ]),
            ),
            (
                int(3),
                Value::Map(vec![
                    (text("id"), Value::Bytes(vec![1, 2, 3])),
                    (text("name"), text("jo@example.com")),
                    (text("displayName"), text("Jo")),
                ]),
            ),
            (
                int(4),
                Value::Array(vec![
                    Value::Map(vec![
                        (text("alg"), int(-8)),
                        (text("type"), text("public-key")),
                    ]),
                    Value::Map(vec![
                        (text("alg"), int(-7)),
                        (text("type"), text("public-key")),
                    ]),
                ]),
            ),
        ];
        entries.extend(extra);
        Value::Map(entries)
    }

    #[test]
    fn parses_a_full_request() {
        let req = MakeCredential::parse(&sample(vec![
            (
                int(5),
                Value::Array(vec![Value::Map(vec![
                    (text("id"), Value::Bytes(vec![9; 16])),
                    (text("type"), text("public-key")),
                ])]),
            ),
            (int(6), Value::Map(vec![(text("credProtect"), int(2))])),
            (
                int(7),
                Value::Map(vec![
                    (text("rk"), Value::Bool(true)),
                    (text("uv"), Value::Bool(true)),
                ]),
            ),
        ]))
        .unwrap();
        assert_eq!(req.rp.id, "example.com");
        assert_eq!(req.user.display_name.as_deref(), Some("Jo"));
        assert_eq!(req.algorithms, vec![-8, -7]);
        assert!(req.wants_es256());
        assert_eq!(req.exclude_list, vec![vec![9; 16]]);
        assert!(req.rk && req.uv);
        assert!(!req.is_selection_probe());
    }

    #[test]
    fn missing_and_mistyped_fields() {
        let v = Value::Map(vec![(int(1), Value::Bytes(vec![0; 32]))]);
        assert_eq!(MakeCredential::parse(&v), Err(CtapError::MissingParameter));
        let v = sample(vec![]);
        let Value::Map(mut e) = v else { unreachable!() };
        e[0].1 = text("nope");
        assert_eq!(
            MakeCredential::parse(&Value::Map(e)),
            Err(CtapError::CborUnexpectedType)
        );
        assert_eq!(
            MakeCredential::parse(&int(1)),
            Err(CtapError::CborUnexpectedType)
        );
    }

    #[test]
    fn up_false_is_an_invalid_option() {
        let v = sample(vec![(
            int(7),
            Value::Map(vec![(text("up"), Value::Bool(false))]),
        )]);
        assert_eq!(MakeCredential::parse(&v), Err(CtapError::InvalidOption));
    }

    #[test]
    fn empty_pin_auth_is_the_probe() {
        let req = MakeCredential::parse(&sample(vec![
            (int(8), Value::Bytes(vec![])),
            (int(9), int(1)),
        ]))
        .unwrap();
        assert!(req.is_selection_probe());
        assert_eq!(req.pin_protocol, Some(1));
    }
}
