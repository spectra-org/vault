//! The request pieces shared by makeCredential and getAssertion: RP and user
//! entities, credential descriptors, options (WebAuthn §5.4, CTAP 2.0 §5.1).

use ciborium::value::Value;

use super::CtapError;
use crate::cbor::{Map, as_array, as_bool, as_bytes, as_int, as_text};

/// PublicKeyCredentialRpEntity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RpEntity {
    pub id: String,
    pub name: Option<String>,
}

/// PublicKeyCredentialUserEntity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserEntity {
    /// The user handle (at most 64 bytes).
    pub id: Vec<u8>,
    pub name: Option<String>,
    pub display_name: Option<String>,
}

pub(crate) fn required(v: Option<&Value>) -> Result<&Value, CtapError> {
    v.ok_or(CtapError::MissingParameter)
}

fn opt_text(m: &Map, key: &str) -> Result<Option<String>, CtapError> {
    m.text_key(key)
        .map(|v| as_text(v).map(str::to_owned))
        .transpose()
}

pub(crate) fn rp(v: &Value) -> Result<RpEntity, CtapError> {
    let m = Map::of(v)?;
    Ok(RpEntity {
        id: as_text(required(m.text_key("id"))?)?.to_owned(),
        name: opt_text(&m, "name")?,
    })
}

pub(crate) fn user(v: &Value) -> Result<UserEntity, CtapError> {
    let m = Map::of(v)?;
    let id = as_bytes(required(m.text_key("id"))?)?.to_vec();
    if id.len() > 64 {
        return Err(CtapError::InvalidLength);
    }
    Ok(UserEntity {
        id,
        name: opt_text(&m, "name")?,
        display_name: opt_text(&m, "displayName")?,
    })
}

/// The ids of a list of PublicKeyCredentialDescriptors; entries of another
/// type than "public-key" are skipped (WebAuthn: ignore unknown types).
pub(crate) fn descriptor_ids(v: &Value) -> Result<Vec<Vec<u8>>, CtapError> {
    let mut ids = Vec::new();
    for d in as_array(v)? {
        let m = Map::of(d)?;
        let kind = as_text(required(m.text_key("type"))?)?;
        let id = as_bytes(required(m.text_key("id"))?)?;
        if kind == "public-key" {
            ids.push(id.to_vec());
        }
    }
    Ok(ids)
}

/// The algorithms of pubKeyCredParams with type "public-key", in order.
pub(crate) fn algorithms(v: &Value) -> Result<Vec<i64>, CtapError> {
    let mut algs = Vec::new();
    for p in as_array(v)? {
        let m = Map::of(p)?;
        let kind = as_text(required(m.text_key("type"))?)?;
        let alg = as_int(required(m.text_key("alg"))?)?;
        if kind == "public-key" {
            algs.push(alg);
        }
    }
    Ok(algs)
}

/// The options map: (rk, up, uv), each `None` when absent.
pub(crate) fn options(v: &Value) -> Result<[Option<bool>; 3], CtapError> {
    let m = Map::of(v)?;
    let get = |k| m.text_key(k).map(as_bool).transpose();
    Ok([get("rk")?, get("up")?, get("uv")?])
}

/// The pinAuth parameter (bytes; empty = the "select me" probe).
pub(crate) fn pin_auth(v: Option<&Value>) -> Result<Option<Vec<u8>>, CtapError> {
    v.map(|v| as_bytes(v).map(<[u8]>::to_vec)).transpose()
}

pub(crate) fn client_data_hash(v: Option<&Value>) -> Result<Vec<u8>, CtapError> {
    let h = as_bytes(required(v)?)?;
    if h.len() != 32 {
        return Err(CtapError::InvalidLength);
    }
    Ok(h.to_vec())
}
