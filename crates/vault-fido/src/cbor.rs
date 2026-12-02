//! CBOR in CTAP2's canonical form (CTAP 2.0 §6 "Message Encoding") and
//! typed access to decoded request maps.

use ciborium::value::{Integer, Value};

use crate::ctap2::CtapError;

/// Encodes `value` canonically: every map's keys sorted by major type, then
/// encoded length, then bytes; integers in their shortest form (ciborium's).
pub fn encode(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    ciborium::ser::into_writer(&canonical(value.clone()), &mut out)
        .expect("writing CBOR into a Vec cannot fail");
    out
}

/// Decodes one CBOR item; trailing bytes or bad CBOR are `InvalidCbor`.
pub fn decode(bytes: &[u8]) -> Result<Value, CtapError> {
    let mut reader = bytes;
    let value: Value =
        ciborium::de::from_reader(&mut reader).map_err(|_| CtapError::InvalidCbor)?;
    if !reader.is_empty() {
        return Err(CtapError::InvalidCbor);
    }
    Ok(value)
}

fn canonical(value: Value) -> Value {
    match value {
        Value::Map(entries) => {
            let mut keyed: Vec<(Vec<u8>, Value, Value)> = entries
                .into_iter()
                .map(|(k, v)| {
                    let k = canonical(k);
                    let mut bytes = Vec::new();
                    ciborium::ser::into_writer(&k, &mut bytes).expect("Vec write");
                    (bytes, k, canonical(v))
                })
                .collect();
            keyed.sort_by(|a, b| {
                (a.0[0] >> 5, a.0.len(), &a.0).cmp(&(b.0[0] >> 5, b.0.len(), &b.0))
            });
            Value::Map(keyed.into_iter().map(|(_, k, v)| (k, v)).collect())
        }
        Value::Array(items) => Value::Array(items.into_iter().map(canonical).collect()),
        other => other,
    }
}

/// An integer map key or value.
pub fn int(n: i64) -> Value {
    Value::Integer(Integer::from(n))
}

/// A text value.
pub fn text(s: &str) -> Value {
    Value::Text(s.to_owned())
}

/// A decoded CBOR map with typed lookups. Missing keys are `None`; wrong
/// types are `CborUnexpectedType`.
pub struct Map<'a>(&'a [(Value, Value)]);

impl<'a> Map<'a> {
    pub fn of(value: &'a Value) -> Result<Self, CtapError> {
        match value {
            Value::Map(entries) => Ok(Map(entries)),
            _ => Err(CtapError::CborUnexpectedType),
        }
    }

    /// The value under integer key `key`.
    pub fn int_key(&self, key: i64) -> Option<&'a Value> {
        self.0
            .iter()
            .find(|(k, _)| as_int(k).ok() == Some(key))
            .map(|(_, v)| v)
    }

    /// The value under text key `key`.
    pub fn text_key(&self, key: &str) -> Option<&'a Value> {
        self.0
            .iter()
            .find(|(k, _)| matches!(k, Value::Text(t) if t == key))
            .map(|(_, v)| v)
    }
}

pub fn as_int(v: &Value) -> Result<i64, CtapError> {
    match v {
        Value::Integer(i) => i64::try_from(*i).map_err(|_| CtapError::CborUnexpectedType),
        _ => Err(CtapError::CborUnexpectedType),
    }
}

pub fn as_bytes(v: &Value) -> Result<&[u8], CtapError> {
    match v {
        Value::Bytes(b) => Ok(b),
        _ => Err(CtapError::CborUnexpectedType),
    }
}

pub fn as_text(v: &Value) -> Result<&str, CtapError> {
    match v {
        Value::Text(t) => Ok(t),
        _ => Err(CtapError::CborUnexpectedType),
    }
}

pub fn as_bool(v: &Value) -> Result<bool, CtapError> {
    match v {
        Value::Bool(b) => Ok(*b),
        _ => Err(CtapError::CborUnexpectedType),
    }
}

pub fn as_array(v: &Value) -> Result<&[Value], CtapError> {
    match v {
        Value::Array(a) => Ok(a),
        _ => Err(CtapError::CborUnexpectedType),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_keys_sort_canonically() {
        // CTAP 2.0 §6: ints before text, shorter before longer, then bytes.
        let map = Value::Map(vec![
            (text("aa"), int(0)),
            (int(-1), int(0)),
            (text("b"), int(0)),
            (int(24), int(0)),
            (int(3), int(0)),
            (int(-25), int(0)),
            (int(1), int(0)),
        ]);
        let bytes = encode(&map);
        let expected = [
            0xa7, // map(7)
            0x01, 0x00, // 1
            0x03, 0x00, // 3
            0x18, 0x18, 0x00, // 24
            0x20, 0x00, // -1
            0x38, 0x18, 0x00, // -25
            0x61, b'b', 0x00, // "b"
            0x62, b'a', b'a', 0x00, // "aa"
        ];
        assert_eq!(bytes, expected);
    }

    #[test]
    fn nested_maps_are_sorted_too() {
        let inner = Value::Map(vec![
            (text("up"), Value::Bool(true)),
            (text("rk"), Value::Bool(true)),
        ]);
        let outer = Value::Array(vec![inner]);
        let bytes = encode(&outer);
        assert_eq!(&bytes[..5], &[0x81, 0xa2, 0x62, b'r', b'k']);
    }

    #[test]
    fn decode_rejects_trailing_bytes_and_garbage() {
        assert_eq!(decode(&[0x01, 0x02]), Err(CtapError::InvalidCbor));
        assert_eq!(decode(&[0xff]), Err(CtapError::InvalidCbor));
        assert!(decode(&[0xa0]).is_ok());
    }

    #[test]
    fn typed_lookups() {
        let v = decode(&encode(&Value::Map(vec![
            (int(1), Value::Bytes(vec![1, 2])),
            (text("id"), text("x")),
        ])))
        .unwrap();
        let m = Map::of(&v).unwrap();
        assert_eq!(as_bytes(m.int_key(1).unwrap()).unwrap(), &[1, 2]);
        assert_eq!(as_text(m.text_key("id").unwrap()).unwrap(), "x");
        assert!(m.int_key(2).is_none());
        assert_eq!(
            as_text(m.int_key(1).unwrap()),
            Err(CtapError::CborUnexpectedType)
        );
    }
}
