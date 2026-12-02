//! P-256 passkey keys: generation, PKCS#8 DER (Bitwarden's `keyValue`, as
//! base64url), ES256 signatures.

use base64::Engine;
use base64::engine::general_purpose::{
    STANDARD_NO_PAD_INDIFFERENT, URL_SAFE_NO_PAD, URL_SAFE_NO_PAD_INDIFFERENT,
};
use p256::SecretKey;
use p256::ecdsa::{Signature, SigningKey, signature::Signer};
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey};

use super::cose::CoseKey;
use crate::ctap2::CtapError;

/// A new P-256 key: its PKCS#8 DER and its public COSE key.
pub struct Passkey;

impl Passkey {
    /// Generates a key from the OS random source.
    pub fn generate() -> (Vec<u8>, CoseKey) {
        let secret = loop {
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed).expect("the OS random source failed");
            // Zero or ≥ the group order: draw again (probability ~2^-32).
            let key = SecretKey::from_slice(&seed);
            seed.fill(0);
            if let Ok(key) = key {
                break key;
            }
        };
        let der = secret
            .to_pkcs8_der()
            .expect("a P-256 key always encodes")
            .as_bytes()
            .to_vec();
        let cose = CoseKey::from_verifying_key(SigningKey::from(&secret).verifying_key());
        (der, cose)
    }
}

/// The public COSE key of a PKCS#8 DER private key.
pub fn public_key(pkcs8_der: &[u8]) -> Result<CoseKey, CtapError> {
    let key = signing_key(pkcs8_der)?;
    Ok(CoseKey::from_verifying_key(key.verifying_key()))
}

/// ES256 over `auth_data || client_data_hash`, DER-encoded (as WebAuthn
/// wants). A key that does not parse is `Other`.
pub fn sign_assertion(
    pkcs8_der: &[u8],
    auth_data: &[u8],
    client_data_hash: &[u8],
) -> Result<Vec<u8>, CtapError> {
    let key = signing_key(pkcs8_der)?;
    let mut msg = Vec::with_capacity(auth_data.len() + client_data_hash.len());
    msg.extend_from_slice(auth_data);
    msg.extend_from_slice(client_data_hash);
    let sig: Signature = key.sign(&msg);
    Ok(sig.to_der().as_bytes().to_vec())
}

/// Bitwarden's `keyValue` (base64url PKCS#8 DER; padding and the standard
/// alphabet are accepted too) to DER bytes. Checks that it is a P-256 key.
pub fn key_from_b64url(key_value: &str) -> Result<Vec<u8>, CtapError> {
    let der = URL_SAFE_NO_PAD_INDIFFERENT
        .decode(key_value)
        .or_else(|_| STANDARD_NO_PAD_INDIFFERENT.decode(key_value))
        .map_err(|_| CtapError::Other)?;
    signing_key(&der)?;
    Ok(der)
}

/// DER bytes to Bitwarden's `keyValue` (base64url, no padding).
pub fn key_to_b64url(pkcs8_der: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(pkcs8_der)
}

fn signing_key(pkcs8_der: &[u8]) -> Result<SigningKey, CtapError> {
    SigningKey::from_pkcs8_der(pkcs8_der).map_err(|_| CtapError::Other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{VerifyingKey, signature::Verifier};

    #[test]
    fn generated_key_signs_and_verifies() {
        let (der, cose) = Passkey::generate();
        assert_eq!(public_key(&der).unwrap(), cose);
        let sig = sign_assertion(&der, b"auth", &[7; 32]).unwrap();
        let vk: VerifyingKey = cose.verifying_key().unwrap();
        let sig = Signature::from_der(&sig).unwrap();
        let mut msg = b"auth".to_vec();
        msg.extend_from_slice(&[7; 32]);
        vk.verify(&msg, &sig).unwrap();
        assert!(vk.verify(b"other", &sig).is_err());
    }

    #[test]
    fn b64url_round_trip() {
        let (der, _) = Passkey::generate();
        let s = key_to_b64url(&der);
        assert!(!s.contains('=') && !s.contains('+') && !s.contains('/'));
        assert_eq!(key_from_b64url(&s).unwrap(), der);
        let std = base64::engine::general_purpose::STANDARD.encode(&der);
        assert_eq!(key_from_b64url(&std).unwrap(), der);
    }

    #[test]
    fn bad_keys_are_errors() {
        assert_eq!(key_from_b64url("AAAA"), Err(CtapError::Other));
        assert_eq!(key_from_b64url("!!"), Err(CtapError::Other));
        assert_eq!(
            sign_assertion(&[1, 2, 3], b"", b"").unwrap_err(),
            CtapError::Other
        );
    }
}
