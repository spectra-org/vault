//! A whole exchange as a browser would run it: INIT, getInfo, makeCredential,
//! getAssertion through `Transport` + `Authenticator`, then the assertion
//! signature checked against the attested public key.

use std::time::Instant;

use ciborium::value::Value;
use p256::ecdsa::{Signature, signature::Verifier};
use spectra_vault_fido::cbor::{self, Map, as_bytes, int, text};
use spectra_vault_fido::cred::{
    AuthData, credential_id_bytes, credential_id_string, flags, key_from_b64url, key_to_b64url,
    rp_id_hash,
};
use spectra_vault_fido::ctap2::{AAGUID, command};
use spectra_vault_fido::hid::{BROADCAST_CID, Cmd, KeepaliveStatus, Out, Transport, cmd, frame};
use spectra_vault_fido::{Assertion, Authenticator, NewCred, Request};

/// The host side: sends a message, collects the reply reports, reassembles.
struct Host {
    cid: u32,
}

impl Host {
    fn init(t: &mut Transport) -> Host {
        let nonce = [9u8; 8];
        let out = t.report(
            &frame::fragment(BROADCAST_CID, cmd::INIT, &nonce)[0],
            Instant::now(),
        );
        let Out::Send(r) = &out[0] else {
            panic!("INIT reply")
        };
        assert_eq!(&r[7..15], &nonce);
        Host {
            cid: u32::from_be_bytes([r[15], r[16], r[17], r[18]]),
        }
    }

    /// Sends a CBOR request; returns the payload the authenticator side sees.
    fn send(&self, t: &mut Transport, payload: &[u8]) -> (u32, Vec<u8>) {
        let mut got = None;
        for r in frame::fragment(self.cid, cmd::CBOR, payload) {
            for o in t.report(&r, Instant::now()) {
                if let Out::Request {
                    cid,
                    cmd: Cmd::Cbor,
                    payload,
                } = o
                {
                    got = Some((cid, payload));
                }
            }
        }
        got.expect("a complete request")
    }

    fn receive(&self, reports: &[[u8; 64]]) -> Vec<u8> {
        let frame::Packet::Init {
            cid,
            cmd: c,
            len,
            data,
        } = frame::parse(&reports[0])
        else {
            panic!()
        };
        assert_eq!((cid, c), (self.cid, cmd::CBOR));
        let mut buf = data.to_vec();
        for (i, r) in reports[1..].iter().enumerate() {
            let frame::Packet::Cont { seq, data, .. } = frame::parse(r) else {
                panic!()
            };
            assert_eq!(seq as usize, i);
            buf.extend_from_slice(data);
        }
        buf.truncate(len);
        buf
    }
}

fn request(command: u8, params: Value) -> Vec<u8> {
    let mut p = vec![command];
    p.extend(cbor::encode(&params));
    p
}

fn map_of(reply: &[u8]) -> Value {
    assert_eq!(reply[0], 0x00, "status success, got {:#04x}", reply[0]);
    cbor::decode(&reply[1..]).unwrap()
}

#[test]
fn register_then_sign_in() {
    let mut t = Transport::new();
    let host = Host::init(&mut t);

    // getInfo.
    let (cid, payload) = host.send(&mut t, &[command::GET_INFO]);
    let req = Request::parse(&payload).unwrap();
    let reply = Authenticator::immediate(&req).unwrap();
    let info = host.receive(&t.respond(cid, Cmd::Cbor, &reply));
    let info = map_of(&info);
    assert_eq!(
        as_bytes(Map::of(&info).unwrap().int_key(3).unwrap()).unwrap(),
        &AAGUID
    );

    // makeCredential (discoverable, uv), long enough to need continuation packets.
    let make = request(
        command::MAKE_CREDENTIAL,
        Value::Map(vec![
            (int(1), Value::Bytes(vec![0xc1; 32])),
            (
                int(2),
                Value::Map(vec![
                    (text("id"), text("login.example.com")),
                    (text("name"), text("Example")),
                ]),
            ),
            (
                int(3),
                Value::Map(vec![
                    (text("id"), Value::Bytes(vec![0x42; 32])),
                    (text("name"), text("jo@example.com")),
                    (text("displayName"), text("Jo Example")),
                ]),
            ),
            (
                int(4),
                Value::Array(vec![Value::Map(vec![
                    (text("alg"), int(-7)),
                    (text("type"), text("public-key")),
                ])]),
            ),
            (
                int(7),
                Value::Map(vec![
                    (text("rk"), Value::Bool(true)),
                    (text("uv"), Value::Bool(true)),
                ]),
            ),
        ]),
    );
    let (cid, payload) = host.send(&mut t, &make);
    let Request::MakeCredential(req) = Request::parse(&payload).unwrap() else {
        panic!()
    };
    Authenticator::check_make_credential(&req, |_| false, |_, _| false).unwrap();
    let ka = t.keepalive(cid, KeepaliveStatus::UpNeeded);
    assert_eq!(ka[4], 0x80 | cmd::KEEPALIVE);
    let new = NewCred::generate(true);
    let reply = Authenticator::make_credential(&req, &new, true).unwrap();
    let reports = t.respond(cid, Cmd::Cbor, &reply);
    assert!(reports.len() > 1, "fragmented");
    let made = map_of(&host.receive(&reports));
    let made = Map::of(&made).unwrap();
    let auth = AuthData::parse(as_bytes(made.int_key(2).unwrap()).unwrap()).unwrap();
    assert_eq!(auth.rp_id_hash, rp_id_hash("login.example.com"));
    assert_eq!(auth.flags, flags::UP | flags::UV | flags::BE | flags::BS);
    let attested = auth.attested.unwrap();

    // What the vault would store, through Bitwarden's string forms.
    let stored_id = credential_id_string(&attested.cred_id);
    let stored_key = key_to_b64url(&new.pkcs8);

    // getAssertion with an empty allowList (discoverable sign-in).
    let get = request(
        command::GET_ASSERTION,
        Value::Map(vec![
            (int(1), text("login.example.com")),
            (int(2), Value::Bytes(vec![0xd2; 32])),
        ]),
    );
    let (cid, payload) = host.send(&mut t, &get);
    let Request::GetAssertion(req) = Request::parse(&payload).unwrap() else {
        panic!()
    };
    Authenticator::check_get_assertion(&req, |_, _| false).unwrap();
    let chosen = Assertion {
        pkcs8: key_from_b64url(&stored_key).unwrap(),
        cred_id: credential_id_bytes(&stored_id).unwrap(),
        counter: 0,
        user_handle: vec![0x42; 32],
        user_name: Some("jo@example.com".into()),
        display_name: Some("Jo Example".into()),
        discoverable: true,
        backed_up: true,
    };
    let reply = Authenticator::get_assertion(&req, Some(&chosen), true).unwrap();
    let got = map_of(&host.receive(&t.respond(cid, Cmd::Cbor, &reply)));
    let got = Map::of(&got).unwrap();
    let cred = Map::of(got.int_key(1).unwrap()).unwrap();
    assert_eq!(
        as_bytes(cred.text_key("id").unwrap()).unwrap(),
        &attested.cred_id[..]
    );
    let auth_bytes = as_bytes(got.int_key(2).unwrap()).unwrap();
    let auth = AuthData::parse(auth_bytes).unwrap();
    assert!(auth.attested.is_none());
    assert_eq!(auth.flags, flags::UP | flags::UV | flags::BE | flags::BS);
    let user = Map::of(got.int_key(4).unwrap()).unwrap();
    assert_eq!(as_bytes(user.text_key("id").unwrap()).unwrap(), &[0x42; 32]);

    // The relying party's check: ES256 over authData || clientDataHash.
    let sig = Signature::from_der(as_bytes(got.int_key(3).unwrap()).unwrap()).unwrap();
    let mut signed = auth_bytes.to_vec();
    signed.extend_from_slice(&[0xd2; 32]);
    let vk = attested.public_key.verifying_key().unwrap();
    vk.verify(&signed, &sig).unwrap();
    signed[0] ^= 1;
    assert!(vk.verify(&signed, &sig).is_err());
}

#[test]
fn cancel_during_a_prompt() {
    let mut t = Transport::new();
    let host = Host::init(&mut t);
    let get = request(
        command::GET_ASSERTION,
        Value::Map(vec![
            (int(1), text("example.com")),
            (int(2), Value::Bytes(vec![1; 32])),
        ]),
    );
    let (cid, _) = host.send(&mut t, &get);
    let out = t.report(&frame::fragment(cid, cmd::CANCEL, &[])[0], Instant::now());
    assert_eq!(out, vec![Out::Cancel { cid }]);
    let reply = spectra_vault_fido::CtapError::KeepaliveCancel.reply();
    assert_eq!(host.receive(&t.respond(cid, Cmd::Cbor, &reply)), vec![0x2d]);
}
