//! SSH keys from vault items (105): the OpenSSH private key text Bitwarden
//! stores, parsed with `ssh-key`; public blobs for the identity list and
//! signatures in the agent's format (RSA: rsa-sha2-256/512 as asked; SHA-1
//! `ssh-rsa` is refused).

use signature::Signer;
use ssh_encoding::Encode;
use ssh_key::{Algorithm, HashAlg, PrivateKey, Signature, private::KeypairData};

use super::wire::{RSA_SHA2_256, RSA_SHA2_512};
use crate::secret::Secret;

pub struct Key {
    key: PrivateKey,
}

impl Key {
    pub fn parse(openssh: &Secret) -> Option<Self> {
        let key = PrivateKey::from_openssh(openssh.bytes()).ok()?;
        (!key.is_encrypted()).then_some(Self { key })
    }

    /// The public key's wire blob.
    pub fn blob(&self) -> Vec<u8> {
        self.key.public_key().to_bytes().unwrap_or_default()
    }

    pub fn fingerprint(&self) -> String {
        self.key.fingerprint(HashAlg::Sha256).to_string()
    }

    /// The agent's signature string (algorithm + blob), or `None`.
    pub fn sign(&self, data: &[u8], flags: u32) -> Option<Vec<u8>> {
        let sig = match self.key.key_data() {
            KeypairData::Rsa(rsa) => {
                use rsa09::pkcs1v15::SigningKey;
                use rsa09::sha2::{Sha256, Sha512};
                use rsa09::signature::{SignatureEncoding, Signer as _};
                let k = rsa_private(rsa)?;
                let (hash, s) = if flags & RSA_SHA2_512 != 0 {
                    (
                        HashAlg::Sha512,
                        SigningKey::<Sha512>::new(k).try_sign(data).ok()?.to_vec(),
                    )
                } else if flags & RSA_SHA2_256 != 0 {
                    (
                        HashAlg::Sha256,
                        SigningKey::<Sha256>::new(k).try_sign(data).ok()?.to_vec(),
                    )
                } else {
                    return None;
                };
                Signature::new(Algorithm::Rsa { hash: Some(hash) }, s).ok()?
            }
            _ => self.key.try_sign(data).ok()?,
        };
        let mut out = Vec::new();
        sig.encode(&mut out).ok()?;
        Some(out)
    }
}

/// ssh-key 0.6.7's own conversion passes `p` twice instead of `p, q`
/// (and fails), so the key is built from its parts here.
fn rsa_private(k: &ssh_key::private::RsaKeypair) -> Option<rsa09::RsaPrivateKey> {
    let n = |m: &ssh_key::Mpint| m.as_positive_bytes().map(rsa09::BigUint::from_bytes_be);
    rsa09::RsaPrivateKey::from_components(
        n(&k.public.n)?,
        n(&k.public.e)?,
        n(&k.private.d)?,
        vec![n(&k.private.p)?, n(&k.private.q)?],
    )
    .ok()
}

/// `SHA256:…` of a host key blob (as `ssh-keygen -l` prints it).
pub fn blob_fingerprint(blob: &[u8]) -> String {
    ssh_key::PublicKey::from_bytes(blob)
        .map(|k| k.fingerprint(HashAlg::Sha256).to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use signature::Verifier;

    fn load(name: &str) -> Key {
        let text = match name {
            "ed25519" => include_str!("../bitwarden/testdata/ed25519"),
            _ => include_str!("../bitwarden/testdata/rsa"),
        };
        Key::parse(&Secret::text(text.into())).unwrap()
    }

    fn verify(k: &Key, data: &[u8], sig: &[u8]) {
        let pk = ssh_key::PublicKey::from_bytes(&k.blob()).unwrap();
        let s = Signature::try_from(sig).unwrap();
        pk.key_data().verify(data, &s).unwrap();
    }

    #[test]
    fn signs_and_verifies() {
        let ed = load("ed25519");
        assert!(ed.fingerprint().starts_with("SHA256:"));
        assert_eq!(blob_fingerprint(&ed.blob()), ed.fingerprint());
        let s = ed.sign(b"hello", 0).unwrap();
        verify(&ed, b"hello", &s);
        let rsa = load("rsa");
        assert!(rsa.sign(b"x", 0).is_none(), "no SHA-1");
        for flags in [RSA_SHA2_256, RSA_SHA2_512] {
            let s = rsa
                .sign(b"hello", flags)
                .unwrap_or_else(|| panic!("flags {flags}"));
            verify(&rsa, b"hello", &s);
        }
        assert!(Key::parse(&Secret::text("nope".into())).is_none());
    }
}
