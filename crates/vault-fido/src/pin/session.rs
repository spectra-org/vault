//! The authenticator's PIN/UV state for one connection: the key-agreement
//! key, the pinUvAuthToken, wrong-PIN tries and a running credential
//! enumeration. The PIN itself is never here: `pin_hash` hands the caller
//! LEFT(SHA-256(PIN), 16) to check (the vault service compares it with its
//! own secrets).

use super::client_pin::{self, ClientPin};
use super::cred_mgmt::RkCred;
use super::crypto::{KeyAgreement, Protocol, Shared};
use crate::ctap2::CtapError;

/// PIN tries reported before the vault locks itself.
pub const MAX_RETRIES: u8 = 8;
/// Wrong PINs in a row that lock the vault (CTAP's pinAuthBlocked).
pub const WRONG_IN_A_ROW: u8 = 3;

/// A running enumeration (the "next" sub-commands continue it).
#[derive(Debug, Default)]
pub enum Pending {
    #[default]
    None,
    Rps(Vec<String>),
    Creds(Vec<RkCred>),
}

pub struct Session {
    key: KeyAgreement,
    token: Option<(Protocol, [u8; 32])>,
    wrong: u8,
    pub pending: Pending,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some((_, t)) = self.token.as_mut() {
            t.fill(0);
        }
    }
}

impl Session {
    pub fn new() -> Self {
        Session {
            key: KeyAgreement::generate(),
            token: None,
            wrong: 0,
            pending: Pending::None,
        }
    }

    pub fn retries(&self) -> u8 {
        MAX_RETRIES.saturating_sub(self.wrong).max(1)
    }

    /// getKeyAgreement.
    pub fn key_agreement(&self, req: &ClientPin) -> Result<Vec<u8>, CtapError> {
        protocol(req)?;
        Ok(client_pin::key_agreement_reply(self.key.cose()))
    }

    /// getPINToken / getPinUvAuthTokenUsingPinWithPermissions, first half:
    /// the shared keys and the PIN hash the platform sent.
    pub fn pin_hash(&mut self, req: &ClientPin) -> Result<(Shared, [u8; 16]), CtapError> {
        let p = protocol(req)?;
        let peer = crate::cbor::decode(
            req.key_agreement
                .as_ref()
                .ok_or(CtapError::MissingParameter)?,
        )?;
        let enc = req
            .pin_hash_enc
            .as_deref()
            .ok_or(CtapError::MissingParameter)?;
        let shared = self.key.shared(p, &peer)?;
        let mut plain = shared.decrypt(enc)?;
        let hash: Result<[u8; 16], _> = plain.as_slice().try_into();
        plain.fill(0);
        Ok((shared, hash.map_err(|_| CtapError::InvalidLength)?))
    }

    /// The PIN was right: a fresh token, encrypted for the platform.
    pub fn issue_token(&mut self, shared: &Shared) -> Result<Vec<u8>, CtapError> {
        self.wrong = 0;
        let mut t = [0u8; 32];
        getrandom::fill(&mut t).expect("the OS random source failed");
        let enc = shared.encrypt(&t)?;
        self.token = Some((shared.protocol, t));
        self.key = KeyAgreement::generate();
        Ok(client_pin::token_reply(enc))
    }

    /// The PIN was wrong: a new key agreement; `PinAuthBlocked` after
    /// `WRONG_IN_A_ROW` (the caller locks the vault and calls `reset_tries`),
    /// else `PinInvalid`.
    pub fn wrong_pin(&mut self) -> CtapError {
        self.key = KeyAgreement::generate();
        self.token = None;
        self.wrong = self.wrong.saturating_add(1);
        if self.wrong >= WRONG_IN_A_ROW {
            CtapError::PinAuthBlocked
        } else {
            CtapError::PinInvalid
        }
    }

    pub fn reset_tries(&mut self) {
        self.wrong = 0;
    }

    /// Checks a pinUvAuthParam over `msg` with the current token.
    pub fn verify(&self, protocol: Option<i64>, msg: &[u8], sig: &[u8]) -> Result<(), CtapError> {
        let (p, t) = self.token.as_ref().ok_or(CtapError::PinAuthInvalid)?;
        let want = Protocol::from_wire(protocol.unwrap_or(1))?;
        if want != *p || !p.verify(t, msg, sig) {
            return Err(CtapError::PinAuthInvalid);
        }
        Ok(())
    }

    /// Test and platform side: the token (to authenticate requests).
    #[cfg(test)]
    pub fn token(&self) -> Option<[u8; 32]> {
        self.token.map(|(_, t)| t)
    }
}

fn protocol(req: &ClientPin) -> Result<Protocol, CtapError> {
    Protocol::from_wire(req.protocol.ok_or(CtapError::MissingParameter)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cbor::{self, Map, as_bytes, int};
    use ciborium::value::Value;
    use sha2::{Digest, Sha256};

    /// The platform: key agreement, pinHashEnc, token.
    fn get_token(s: &mut Session, p: i64, pin: &[u8]) -> (Shared, Vec<u8>, ClientPin) {
        let ka = s
            .key_agreement(
                &ClientPin::parse(&Value::Map(vec![(int(1), int(p)), (int(2), int(2))])).unwrap(),
            )
            .unwrap();
        let v = cbor::decode(&ka[1..]).unwrap();
        let ours = Map::of(&v).unwrap().int_key(1).unwrap().clone();
        let platform = KeyAgreement::generate();
        let proto = Protocol::from_wire(p).unwrap();
        let shared = platform.shared(proto, &ours).unwrap();
        let hash: [u8; 16] = Sha256::digest(pin)[..16].try_into().unwrap();
        let req = ClientPin::parse(&Value::Map(vec![
            (int(1), int(p)),
            (int(2), int(5)),
            (int(3), platform.cose()),
            (int(6), Value::Bytes(shared.encrypt(&hash).unwrap())),
        ]))
        .unwrap();
        (shared, hash.to_vec(), req)
    }

    #[test]
    fn token_flow_both_protocols() {
        for p in [1, 2] {
            let mut s = Session::new();
            let (platform, hash, req) = get_token(&mut s, p, b"1234");
            let (shared, got) = s.pin_hash(&req).unwrap();
            assert_eq!(got.to_vec(), hash);
            let reply = s.issue_token(&shared).unwrap();
            let v = cbor::decode(&reply[1..]).unwrap();
            let enc = as_bytes(Map::of(&v).unwrap().int_key(2).unwrap()).unwrap();
            let token = platform.decrypt(enc).unwrap();
            assert_eq!(token, s.token().unwrap());
            let proto = Protocol::from_wire(p).unwrap();
            let sig = proto.authenticate(&token, &[0xcd; 32]);
            assert!(s.verify(Some(p), &[0xcd; 32], &sig).is_ok());
            assert!(s.verify(Some(p), &[0xce; 32], &sig).is_err());
            assert!(s.verify(Some(3 - p), &[0xcd; 32], &sig).is_err());
        }
    }

    #[test]
    fn wrong_pins_block_after_three() {
        let mut s = Session::new();
        assert_eq!(s.retries(), MAX_RETRIES);
        assert_eq!(s.wrong_pin(), CtapError::PinInvalid);
        assert_eq!(s.wrong_pin(), CtapError::PinInvalid);
        assert_eq!(s.retries(), MAX_RETRIES - 2);
        assert_eq!(s.wrong_pin(), CtapError::PinAuthBlocked);
        s.reset_tries();
        assert_eq!(s.retries(), MAX_RETRIES);
        assert!(s.verify(Some(1), b"m", &[0; 16]).is_err(), "no token yet");
    }
}
