//! authenticatorGetAssertion (0x02) request (CTAP 2.0 §5.2).

use super::CtapError;
use super::entity::{client_data_hash, descriptor_ids, options, pin_auth, required};
use crate::cbor::{Map, as_int, as_text};

/// A parsed getAssertion request. Extensions are ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetAssertion {
    pub rp_id: String,
    pub client_data_hash: Vec<u8>,
    /// allowList credential ids; empty = the RP asks for discoverable ones.
    pub allow_list: Vec<Vec<u8>>,
    /// options.up (default true). False: a silent assertion, no prompt, UP
    /// flag clear.
    pub up: bool,
    /// options.uv (default false).
    pub uv: bool,
    pub pin_auth: Option<Vec<u8>>,
    pub pin_protocol: Option<i64>,
}

impl GetAssertion {
    pub fn parse(params: &ciborium::value::Value) -> Result<Self, CtapError> {
        let m = Map::of(params)?;
        let (mut up, mut uv) = (true, false);
        if let Some(o) = m.int_key(5) {
            let [rk, o_up, o_uv] = options(o)?;
            // CTAP 2.1 §6.2.2 step 5: "rk" is not an option of getAssertion.
            if rk.is_some() {
                return Err(CtapError::UnsupportedOption);
            }
            up = o_up.unwrap_or(true);
            uv = o_uv.unwrap_or(false);
        }
        Ok(GetAssertion {
            rp_id: as_text(required(m.int_key(1))?)?.to_owned(),
            client_data_hash: client_data_hash(m.int_key(2))?,
            allow_list: m
                .int_key(3)
                .map(descriptor_ids)
                .transpose()?
                .unwrap_or_default(),
            up,
            uv,
            pin_auth: pin_auth(m.int_key(6))?,
            pin_protocol: m.int_key(7).map(as_int).transpose()?,
        })
    }

    /// Whether the RP named this credential (or named none, asking for
    /// discoverable credentials: then any of the RP's discoverable ones fit).
    pub fn allows(&self, cred_id: &[u8]) -> bool {
        self.allow_list.is_empty() || self.allow_list.iter().any(|id| id == cred_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cbor::{int, text};
    use ciborium::value::Value;

    fn sample(extra: Vec<(Value, Value)>) -> Value {
        let mut e = vec![
            (int(1), text("example.com")),
            (int(2), Value::Bytes(vec![2; 32])),
        ];
        e.extend(extra);
        Value::Map(e)
    }

    #[test]
    fn defaults() {
        let req = GetAssertion::parse(&sample(vec![])).unwrap();
        assert_eq!(req.rp_id, "example.com");
        assert!(req.up && !req.uv);
        assert!(req.allow_list.is_empty());
        assert!(req.allows(&[1, 2]));
    }

    #[test]
    fn allow_list_and_options() {
        let req = GetAssertion::parse(&sample(vec![
            (
                int(3),
                Value::Array(vec![
                    Value::Map(vec![
                        (text("id"), Value::Bytes(vec![7; 16])),
                        (text("type"), text("public-key")),
                    ]),
                    Value::Map(vec![
                        (text("id"), Value::Bytes(vec![8; 16])),
                        (text("type"), text("other")),
                    ]),
                ]),
            ),
            (
                int(5),
                Value::Map(vec![
                    (text("up"), Value::Bool(false)),
                    (text("uv"), Value::Bool(true)),
                ]),
            ),
        ]))
        .unwrap();
        assert_eq!(req.allow_list, vec![vec![7; 16]]);
        assert!(req.allows(&[7; 16]) && !req.allows(&[8; 16]));
        assert!(!req.up && req.uv);
    }

    #[test]
    fn errors() {
        let rk = sample(vec![(
            int(5),
            Value::Map(vec![(text("rk"), Value::Bool(true))]),
        )]);
        assert_eq!(GetAssertion::parse(&rk), Err(CtapError::UnsupportedOption));
        let short = Value::Map(vec![
            (int(1), text("a")),
            (int(2), Value::Bytes(vec![0; 31])),
        ]);
        assert_eq!(GetAssertion::parse(&short), Err(CtapError::InvalidLength));
        let missing = Value::Map(vec![(int(2), Value::Bytes(vec![0; 32]))]);
        assert_eq!(
            GetAssertion::parse(&missing),
            Err(CtapError::MissingParameter)
        );
    }
}
