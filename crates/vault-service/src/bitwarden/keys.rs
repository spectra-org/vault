//! Bitwarden's keys (105) through `bitwarden-crypto` (GPL-3.0 option):
//! the master key from password + email + KDF, the user key it wraps, the
//! PIN key, item and organisation keys, field decryption.

use std::num::NonZeroU32;
use std::str::FromStr;

use anyhow::{Context, anyhow};
use bitwarden_crypto::{
    BitwardenLegacyKeyBytes, EncString, HashPurpose, Kdf as BwKdf, KeyDecryptable, KeyEncryptable,
    MasterKey, PinKey, Pkcs8PrivateKeyBytes, PrivateKey, SymmetricCryptoKey, UnsignedSharedKey,
};
use serde_json::Value;

use super::http::{field, str_field};
use crate::secret::Secret;
use crate::vault::provider::Kdf;

pub fn bw_kdf(k: &Kdf) -> anyhow::Result<BwKdf> {
    let nz = |v: u32, what: &str| NonZeroU32::new(v).ok_or_else(|| anyhow!("kdf: {what} is 0"));
    Ok(match k.kind {
        0 => BwKdf::PBKDF2 {
            iterations: nz(k.iterations, "iterations")?,
        },
        1 => BwKdf::Argon2id {
            iterations: nz(k.iterations, "iterations")?,
            memory: nz(k.memory.unwrap_or(64), "memory")?,
            parallelism: nz(k.parallelism.unwrap_or(4), "parallelism")?,
        },
        o => anyhow::bail!("kdf: unknown kind {o}"),
    })
}

/// The KDF from a prelogin reply.
pub fn kdf_from(v: &Value) -> Kdf {
    let n = |k: &str| field(v, k).as_u64().map(|x| x as u32);
    Kdf {
        kind: n("kdf").unwrap_or(0) as u8,
        iterations: n("kdfIterations").unwrap_or(600_000),
        memory: n("kdfMemory"),
        parallelism: n("kdfParallelism"),
    }
}

pub fn master_key(password: &Secret, email: &str, kdf: &Kdf) -> anyhow::Result<MasterKey> {
    MasterKey::derive(
        password.expose(),
        &email.trim().to_lowercase(),
        &bw_kdf(kdf)?,
    )
    .map_err(|e| anyhow!("deriving the master key: {e}"))
}

/// The hash the server checks at login (base64).
pub fn server_hash(mk: &MasterKey, password: &Secret) -> String {
    mk.derive_master_key_hash(password.bytes(), HashPurpose::ServerAuthorization)
        .to_string()
}

pub fn enc(s: &str) -> anyhow::Result<EncString> {
    EncString::from_str(s).map_err(|e| anyhow!("not an encrypted string: {e}"))
}

pub fn unwrap_user_key(mk: &MasterKey, wrapped: &str) -> anyhow::Result<SymmetricCryptoKey> {
    mk.decrypt_user_key(enc(wrapped)?)
        .map_err(|_| anyhow!("wrong master password"))
}

pub fn pin_key(pin: &Secret, email: &str, kdf: &Kdf) -> anyhow::Result<PinKey> {
    PinKey::derive(
        pin.bytes(),
        email.trim().to_lowercase().as_bytes(),
        &bw_kdf(kdf)?,
    )
    .map_err(|e| anyhow!("deriving the PIN key: {e}"))
}

pub fn wrap_with_pin(user: &SymmetricCryptoKey, pk: &PinKey) -> anyhow::Result<String> {
    Ok(user
        .encrypt_with_key(pk)
        .map_err(|e| anyhow!("wrapping for the PIN: {e}"))?
        .to_string())
}

pub fn unwrap_with_pin(pk: &PinKey, wrapped: &str) -> anyhow::Result<SymmetricCryptoKey> {
    pk.decrypt_user_key(enc(wrapped)?)
        .map_err(|_| anyhow!("wrong PIN"))
}

pub fn key_from_bytes(raw: Vec<u8>) -> anyhow::Result<SymmetricCryptoKey> {
    SymmetricCryptoKey::try_from(&BitwardenLegacyKeyBytes::from(raw))
        .map_err(|e| anyhow!("not a key: {e}"))
}

/// A user key as base64 (for the keyring) and back.
pub fn key_to_b64(k: &SymmetricCryptoKey) -> Secret {
    Secret::text(k.to_base64().to_string())
}

pub fn key_from_b64(s: &Secret) -> anyhow::Result<SymmetricCryptoKey> {
    SymmetricCryptoKey::try_from(s.expose().to_string()).map_err(|_| anyhow!("not a user key"))
}

pub fn decrypt_bytes(s: &str, key: &SymmetricCryptoKey) -> anyhow::Result<Vec<u8>> {
    enc(s)?
        .decrypt_with_key(key)
        .map_err(|e| anyhow!("decrypting: {e}"))
}

pub fn decrypt_text(s: &str, key: &SymmetricCryptoKey) -> anyhow::Result<String> {
    enc(s)?
        .decrypt_with_key(key)
        .map_err(|e| anyhow!("decrypting: {e}"))
}

pub fn encrypt_text(s: &str, key: &SymmetricCryptoKey) -> anyhow::Result<String> {
    Ok(s.encrypt_with_key(key)
        .map_err(|e| anyhow!("encrypting: {e}"))?
        .to_string())
}

pub fn private_key(wrapped: &str, user: &SymmetricCryptoKey) -> anyhow::Result<PrivateKey> {
    let der = decrypt_bytes(wrapped, user).context("private key")?;
    PrivateKey::from_der(&Pkcs8PrivateKeyBytes::from(der)).map_err(|e| anyhow!("private key: {e}"))
}

/// An organisation's key, shared to us with our public key.
#[allow(deprecated)]
pub fn org_key(shared: &str, private: &PrivateKey) -> anyhow::Result<SymmetricCryptoKey> {
    UnsignedSharedKey::from_str(shared)
        .map_err(|e| anyhow!("organisation key: {e}"))?
        .decapsulate_key_unsigned(private)
        .map_err(|e| anyhow!("organisation key: {e}"))
}

/// The organisation keys of a sync's profile, by organisation id.
pub fn org_keys(sync: &Value, private: Option<&PrivateKey>) -> Vec<(String, SymmetricCryptoKey)> {
    let Some(private) = private else {
        return Vec::new();
    };
    field(field(sync, "profile"), "organizations")
        .as_array()
        .map(|orgs| {
            orgs.iter()
                .filter_map(|o| {
                    let id = str_field(o, "id")?;
                    let k = org_key(&str_field(o, "key")?, private).ok()?;
                    Some((id, k))
                })
                .collect()
        })
        .unwrap_or_default()
}
