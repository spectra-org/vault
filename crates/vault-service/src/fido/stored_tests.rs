//! A passkey made by Bitwarden's own code path (the browser extension: a
//! WebCrypto P-256 key exported as PKCS#8, a GUID credential id, the user
//! handle as base64url, counter "0", discoverable "true"), stored encrypted
//! as `login.fido2Credentials[]` is, then decrypted and signed with: the
//! reply must be what Bitwarden's `Fido2AuthenticatorService.getAssertion`
//! produces (flags UP|UV|BE|BS, its counter rule, the user handle, the GUID
//! bytes as id, rpIdHash of the RP id) and verify against the public key.

use bitwarden_crypto::{SymmetricCryptoKey, SymmetricKeyAlgorithm};
use ciborium::value::Value;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use spectra_vault_fido::cbor::{self, Map, as_bytes, int, text};
use spectra_vault_fido::cred::{AuthData, flags, rp_id_hash};
use spectra_vault_fido::ctap2::GetAssertion;
use spectra_vault_fido::{Authenticator, CtapError};

use super::*;
use crate::bitwarden::passkeys::{decrypt, encrypt};
use crate::secret::Secret;

const D: [u8; 32] = [0x5a; 32];
const GUID: &str = "3f2b8c1e-9a4d-4e6f-8b7a-1c2d3e4f5a6b";
const RP: &str = "login.microsoft.com";
/// A handle whose standard base64 has '+' and '/' (as Entra's handles may).
const HANDLE: [u8; 6] = [0xfb, 0xff, 0xbf, 0x01, 0x02, 0x03];

/// WebCrypto's `exportKey("pkcs8")` layout for P-256: ECPrivateKey with the
/// public key and without the optional curve parameters.
fn webcrypto_pkcs8(d: &[u8; 32]) -> (Vec<u8>, VerifyingKey) {
    let sk = SigningKey::from_slice(d).unwrap();
    let vk = *sk.verifying_key();
    let point = vk.to_encoded_point(false);
    let mut der = vec![0x30, 0x81, 0x87, 0x02, 0x01, 0x00, 0x30, 0x13];
    der.extend_from_slice(&[0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01]);
    der.extend_from_slice(&[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07]);
    der.extend_from_slice(&[0x04, 0x6d, 0x30, 0x6b, 0x02, 0x01, 0x01, 0x04, 0x20]);
    der.extend_from_slice(d);
    der.extend_from_slice(&[0xa1, 0x44, 0x03, 0x42, 0x00]);
    der.extend_from_slice(point.as_bytes());
    assert_eq!(der.len(), 138);
    (der, vk)
}

fn b64url(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// The decrypted view of a Bitwarden-stored credential, through our wire
/// encrypt/decrypt (the shape the server holds).
fn bitwarden_passkey(counter: u32, discoverable: bool) -> (Passkey, VerifyingKey) {
    let (der, vk) = webcrypto_pkcs8(&D);
    let p = Passkey {
        credential_id: GUID.into(),
        rp_id: RP.into(),
        rp_name: "Microsoft".into(),
        user_handle: b64url(&HANDLE),
        user_name: "someone@example.org".into(),
        user_display_name: "Someone".into(),
        counter,
        discoverable,
        key_value: Secret::text(b64url(&der)),
        creation_date: "2026-01-01T00:00:00.000Z".into(),
    };
    let key = SymmetricCryptoKey::make(SymmetricKeyAlgorithm::Aes256CbcHmac);
    let wire = encrypt(&p, &key).unwrap();
    assert!(wire["counter"].is_string() && wire["discoverable"].is_string());
    (decrypt(&wire, &key).unwrap(), vk)
}

fn request(allow: Option<&[u8]>) -> GetAssertion {
    let mut m = vec![(int(1), text(RP)), (int(2), Value::Bytes(vec![0xc4; 32]))];
    if let Some(id) = allow {
        m.push((
            int(3),
            Value::Array(vec![Value::Map(vec![
                (text("id"), Value::Bytes(id.to_vec())),
                (text("type"), text("public-key")),
            ])]),
        ));
    }
    m.push((int(5), Value::Map(vec![(text("uv"), Value::Bool(true))])));
    GetAssertion::parse(&Value::Map(m)).unwrap()
}

/// Signs as the service does (verified user) and checks the reply against
/// Bitwarden's; returns the reply.
fn sign_and_check(p: &Passkey, vk: &VerifyingKey, req: &GetAssertion, counter: u32) -> Vec<u8> {
    let a = assertion(p).unwrap();
    let reply = Authenticator::get_assertion(req, Some(&a), true).unwrap();
    assert_eq!(reply[0], 0);
    let v = cbor::decode(&reply[1..]).unwrap();
    let m = Map::of(&v).unwrap();
    let cred = Map::of(m.int_key(1).unwrap()).unwrap();
    let guid_bytes = spectra_vault_fido::cred::credential_id_bytes(GUID).unwrap();
    assert_eq!(as_bytes(cred.text_key("id").unwrap()).unwrap(), guid_bytes);
    let auth = as_bytes(m.int_key(2).unwrap()).unwrap();
    assert_eq!(auth.len(), 37, "no attested data, no extensions");
    let parsed = AuthData::parse(auth).unwrap();
    assert_eq!(parsed.rp_id_hash, rp_id_hash(RP));
    assert_eq!(
        parsed.flags,
        flags::UP | flags::UV | flags::BE | flags::BS,
        "Bitwarden: userPresence, userVerification, backupEligibility, backupState"
    );
    assert_eq!(parsed.sign_count, counter);
    let user = Map::of(m.int_key(4).expect("the user handle, always")).unwrap();
    assert_eq!(as_bytes(user.text_key("id").unwrap()).unwrap(), HANDLE);
    let sig = as_bytes(m.int_key(3).unwrap()).unwrap();
    let sig = Signature::from_der(sig).expect("a DER ES256 signature");
    let mut signed = auth.to_vec();
    signed.extend_from_slice(&[0xc4; 32]);
    vk.verify(&signed, &sig)
        .expect("verifies with the stored key");
    reply
}

#[test]
fn bitwarden_passkey_signs_like_bitwarden() {
    let (p, vk) = bitwarden_passkey(0, true);
    assert_eq!((p.counter, p.discoverable), (0, true));
    // Usernameless (empty allowList) and with the id named: same reply shape.
    sign_and_check(&p, &vk, &request(None), 0);
    let id = p.id_bytes().unwrap();
    sign_and_check(&p, &vk, &request(Some(&id)), 0);
}

#[test]
fn counters_follow_bitwarden() {
    assert_eq!(next_counter(0), 0, "0 is 'not counted' and stays 0");
    assert_eq!(next_counter(41), 42);
    assert_eq!(next_counter(u32::MAX), u32::MAX);
    let (p, vk) = bitwarden_passkey(41, true);
    sign_and_check(&p, &vk, &request(None), 42);
}

#[test]
fn non_discoverable_still_returns_the_handle_when_named() {
    let (p, vk) = bitwarden_passkey(0, false);
    let id = p.id_bytes().unwrap();
    sign_and_check(&p, &vk, &request(Some(&id)), 0);
    // Usernameless needs a discoverable one (Bitwarden filters the same way).
    let a = assertion(&p).unwrap();
    assert_eq!(
        Authenticator::get_assertion(&request(None), Some(&a), true),
        Err(CtapError::NoCredentials)
    );
}

#[test]
fn user_handles_in_either_alphabet() {
    use base64::Engine;
    let std = base64::engine::general_purpose::STANDARD.encode(HANDLE);
    assert!(std.contains('+') || std.contains('/'), "{std}");
    assert_eq!(user_handle(&std), HANDLE);
    assert_eq!(user_handle(&b64url(&HANDLE)), HANDLE);
    assert_eq!(user_handle(&format!("{}==", b64url(&HANDLE))), HANDLE);
    assert!(user_handle("").is_empty());
    assert!(user_handle("!!").is_empty());
}

#[test]
fn debug_line_has_no_secrets() {
    let (p, vk) = bitwarden_passkey(0, true);
    let reply = sign_and_check(&p, &vk, &request(None), 0);
    let line = super::super::debug::reply(&p.credential_id, "work", &reply);
    assert!(line.contains("cred=3f2b8c… account=work"), "{line}");
    assert!(line.contains("flags=0x1d[UP UV BE BS] counter=0"), "{line}");
    assert!(line.contains("user_handle=yes"), "{line}");
    assert!(line.contains("sig=der("), "{line}");
    assert!(
        line.contains("auth=37B") && line.contains("cred_id=16B"),
        "{line}"
    );
    for secret in [
        p.user_handle.as_str(),
        "someone",
        "Someone",
        p.key_value.expose(),
    ] {
        assert!(!line.contains(secret), "{line}");
    }
}

/// Usernameless (as Teams/Electron asks Entra): the user.id sent is the raw
/// bytes the RP registered (Bitwarden stores them base64url, the SDK's
/// `B64Url::try_from(..).into_bytes()`), never the UTF-8 of that text.
#[test]
fn usernameless_sends_the_registered_user_id_bytes() {
    let registered: Vec<u8> = (0u8..64).map(|i| i.wrapping_mul(37) ^ 0xa5).collect();
    let (mut p, _) = bitwarden_passkey(0, true);
    p.user_handle = b64url(&registered);
    let a = assertion(&p).unwrap();
    let reply = Authenticator::get_assertion(&request(None), Some(&a), true).unwrap();
    let v = cbor::decode(&reply[1..]).unwrap();
    let user = Map::of(Map::of(&v).unwrap().int_key(4).unwrap()).unwrap();
    let sent = as_bytes(user.text_key("id").unwrap()).unwrap();
    assert_eq!(sent, registered.as_slice());
    assert_ne!(sent, p.user_handle.as_bytes());
}

#[test]
fn offered_line_lists_prefixes_only() {
    let line = super::super::debug::candidates(&[(GUID, "work"), ("b64.AAECAwQF", "work")]);
    assert_eq!(
        line,
        "vault: passkeys debug: offered 2 [3f2b8c…@work, b64.AA…@work]"
    );
}
