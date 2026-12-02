use ciborium::value::Value;

use super::*;
use crate::cbor::{self, Map, as_bytes, int, text};

fn make_req(extra: Vec<(Value, Value)>, algs: &[i64]) -> MakeCredential {
    let params = algs
        .iter()
        .map(|a| {
            Value::Map(vec![
                (text("alg"), int(*a)),
                (text("type"), text("public-key")),
            ])
        })
        .collect();
    let mut e = vec![
        (int(1), Value::Bytes(vec![0x11; 32])),
        (int(2), Value::Map(vec![(text("id"), text("example.com"))])),
        (
            int(3),
            Value::Map(vec![(text("id"), Value::Bytes(vec![1, 2, 3]))]),
        ),
        (int(4), Value::Array(params)),
    ];
    e.extend(extra);
    MakeCredential::parse(&Value::Map(e)).unwrap()
}

fn get_req(allow: &[&[u8]], up: bool) -> GetAssertion {
    let list = allow
        .iter()
        .map(|id| {
            Value::Map(vec![
                (text("id"), Value::Bytes(id.to_vec())),
                (text("type"), text("public-key")),
            ])
        })
        .collect();
    GetAssertion::parse(&Value::Map(vec![
        (int(1), text("example.com")),
        (int(2), Value::Bytes(vec![0x22; 32])),
        (int(3), Value::Array(list)),
        (int(5), Value::Map(vec![(text("up"), Value::Bool(up))])),
    ]))
    .unwrap()
}

fn stored(discoverable: bool) -> Assertion {
    let c = NewCred::generate(true);
    Assertion {
        pkcs8: c.pkcs8,
        cred_id: c.cred_id,
        counter: 0,
        user_handle: vec![1, 2, 3],
        user_name: Some("jo".into()),
        display_name: Some("Jo".into()),
        discoverable,
        backed_up: true,
    }
}

fn reply_map(r: &[u8]) -> Value {
    assert_eq!(r[0], 0, "success");
    cbor::decode(&r[1..]).unwrap()
}

#[test]
fn immediate_answers() {
    assert_eq!(
        Authenticator::immediate(&Request::GetInfo),
        Some(response::get_info())
    );
    assert_eq!(Authenticator::immediate(&Request::Reset), Some(vec![0x27]));
    assert_eq!(
        Authenticator::immediate(&Request::GetNextAssertion),
        Some(vec![0x30])
    );
    let pin = crate::pin::ClientPin::parse(&Value::Map(vec![(int(2), int(1))])).unwrap();
    assert_eq!(Authenticator::immediate(&Request::ClientPin(pin)), None);
    assert_eq!(Authenticator::immediate(&Request::Selection), None);
}

#[test]
fn make_credential_checks() {
    let req = make_req(vec![], &[-8]);
    assert_eq!(
        Authenticator::check_make_credential(&req, |_| false, no_pin),
        Err(Refusal {
            error: CtapError::UnsupportedAlgorithm,
            after_presence: false
        })
    );
    let excl = Value::Array(vec![Value::Map(vec![
        (text("id"), Value::Bytes(vec![4; 16])),
        (text("type"), text("public-key")),
    ])]);
    let req = make_req(vec![(int(5), excl)], &[-7]);
    assert!(Authenticator::check_make_credential(&req, |id| id == [5; 16], no_pin).is_ok());
    assert_eq!(
        Authenticator::check_make_credential(&req, |id| id == [4; 16], no_pin),
        Err(Refusal {
            error: CtapError::CredentialExcluded,
            after_presence: true
        })
    );
    let probe = make_req(
        vec![(int(8), Value::Bytes(vec![])), (int(9), int(1))],
        &[-7],
    );
    assert_eq!(
        Authenticator::check_make_credential(&probe, |_| false, no_pin)
            .unwrap_err()
            .error,
        CtapError::PinInvalid
    );
    let pin = make_req(
        vec![(int(8), Value::Bytes(vec![1; 16])), (int(9), int(1))],
        &[-7],
    );
    assert_eq!(
        Authenticator::check_make_credential(&pin, |_| false, no_pin)
            .unwrap_err()
            .error,
        CtapError::PinAuthInvalid
    );
}

#[test]
fn make_credential_reply_flags() {
    let req = make_req(vec![], &[-7]);
    let cred = NewCred::generate(true);
    let r = Authenticator::make_credential(&req, &cred, true).unwrap();
    let v = reply_map(&r);
    let auth =
        AuthData::parse(as_bytes(Map::of(&v).unwrap().int_key(2).unwrap()).unwrap()).unwrap();
    assert_eq!(auth.flags, flags::UP | flags::UV | flags::BE | flags::BS);
    assert_eq!(auth.rp_id_hash, rp_id_hash("example.com"));
    let at = auth.attested.unwrap();
    assert_eq!(at.aaguid, AAGUID);
    assert_eq!(at.cred_id, cred.cred_id);
    assert_eq!(at.public_key, public_key(&cred.pkcs8).unwrap());
    // Packed self-attestation: ES256 by the new key over authData || cdh.
    let m = Map::of(&v).unwrap();
    assert_eq!(m.int_key(1), Some(&text("packed")));
    let st = Map::of(m.int_key(3).unwrap()).unwrap();
    assert_eq!(st.text_key("alg"), Some(&int(-7)));
    assert!(
        st.text_key("x5c").is_none(),
        "self attestation: no certificate"
    );
    let sig =
        p256::ecdsa::Signature::from_der(as_bytes(st.text_key("sig").unwrap()).unwrap()).unwrap();
    let mut signed = as_bytes(m.int_key(2).unwrap()).unwrap().to_vec();
    signed.extend_from_slice(&[0x11; 32]);
    use p256::ecdsa::signature::Verifier;
    at.public_key
        .verifying_key()
        .unwrap()
        .verify(&signed, &sig)
        .expect("the attestation signature checks with the credential key");
    let unbacked = NewCred {
        backed_up: false,
        ..cred
    };
    let r = Authenticator::make_credential(&req, &unbacked, false).unwrap();
    let v = reply_map(&r);
    let auth =
        AuthData::parse(as_bytes(Map::of(&v).unwrap().int_key(2).unwrap()).unwrap()).unwrap();
    assert_eq!(auth.flags, flags::UP);
}

#[test]
fn assertion_user_fields() {
    let c = stored(true);
    // Discoverable, no allowList, verified: id, name, displayName.
    let r = Authenticator::get_assertion(&get_req(&[], true), Some(&c), true).unwrap();
    let v = reply_map(&r);
    let user = Map::of(Map::of(&v).unwrap().int_key(4).unwrap()).unwrap();
    assert!(user.text_key("name").is_some() && user.text_key("displayName").is_some());
    // Not verified: id only.
    let r = Authenticator::get_assertion(&get_req(&[], true), Some(&c), false).unwrap();
    let v = reply_map(&r);
    let user = Map::of(Map::of(&v).unwrap().int_key(4).unwrap()).unwrap();
    assert!(user.text_key("name").is_none());
    // Non-discoverable via allowList: the user handle alone (as Bitwarden).
    let nd = stored(false);
    let r = Authenticator::get_assertion(&get_req(&[&nd.cred_id], true), Some(&nd), true).unwrap();
    let v = reply_map(&r);
    let user = Map::of(Map::of(&v).unwrap().int_key(4).unwrap()).unwrap();
    assert_eq!(as_bytes(user.text_key("id").unwrap()).unwrap(), &[1, 2, 3]);
    assert!(user.text_key("name").is_none());
    // No stored handle: no user map.
    let mut none = stored(true);
    none.user_handle.clear();
    let r = Authenticator::get_assertion(&get_req(&[], true), Some(&none), true).unwrap();
    assert!(Map::of(&reply_map(&r)).unwrap().int_key(4).is_none());
}

#[test]
fn assertion_refusals_and_silent_mode() {
    let c = stored(false);
    assert_eq!(
        Authenticator::get_assertion(&get_req(&[], true), None, true),
        Err(CtapError::NoCredentials)
    );
    assert_eq!(
        Authenticator::get_assertion(&get_req(&[], true), Some(&c), true),
        Err(CtapError::NoCredentials)
    );
    assert_eq!(
        Authenticator::get_assertion(&get_req(&[&[9; 16]], true), Some(&c), true),
        Err(CtapError::NoCredentials)
    );
    let r = Authenticator::get_assertion(&get_req(&[&c.cred_id], false), Some(&c), false).unwrap();
    let v = reply_map(&r);
    let auth =
        AuthData::parse(as_bytes(Map::of(&v).unwrap().int_key(2).unwrap()).unwrap()).unwrap();
    assert_eq!(auth.flags, flags::BE | flags::BS, "no UP, no UV");
}

#[test]
fn get_assertion_pin_checks() {
    let mut req = get_req(&[], true);
    assert!(Authenticator::check_get_assertion(&req, no_pin).is_ok());
    req.pin_auth = Some(vec![]);
    assert_eq!(
        Authenticator::check_get_assertion(&req, no_pin)
            .unwrap_err()
            .error,
        CtapError::PinInvalid
    );
    req.pin_auth = Some(vec![1]);
    assert_eq!(
        Authenticator::check_get_assertion(&req, no_pin)
            .unwrap_err()
            .error,
        CtapError::PinAuthInvalid
    );
}

fn no_pin(_: Option<i64>, _: &[u8]) -> bool {
    false
}

#[test]
fn a_valid_pin_auth_counts_as_verified() {
    let mut req = get_req(&[], true);
    assert_eq!(Authenticator::check_get_assertion(&req, no_pin), Ok(false));
    req.pin_auth = Some(vec![7; 16]);
    req.pin_protocol = Some(1);
    let ok = |p: Option<i64>, a: &[u8]| p == Some(1) && a == [7; 16];
    assert_eq!(Authenticator::check_get_assertion(&req, ok), Ok(true));
}
