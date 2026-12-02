//! Bitwarden passkeys (105 phase 3): `login.fido2Credentials`, an array of
//! credentials whose every field but `creationDate` is an EncString under
//! the cipher's key (item key, else the user or organisation key). As in
//! Bitwarden's SDK (bitwarden-vault `Fido2Credential`, bitwarden-fido):
//! `credentialId` a GUID (or `b64.`), `keyType` "public-key",
//! `keyAlgorithm` "ECDSA", `keyCurve` "P-256", `keyValue` base64url PKCS#8,
//! `userHandle` base64url, `counter` a decimal string, `discoverable`
//! "true"/"false", `creationDate` RFC 3339 in plain text.

use bitwarden_crypto::SymmetricCryptoKey;
use serde_json::{Value, json};

use super::http::{field, str_field};
use super::keys::{decrypt_text, encrypt_text};
use crate::secret::Secret;
use crate::vault::passkey::Passkey;

fn text(v: &Value, key: &SymmetricCryptoKey) -> anyhow::Result<String> {
    match v.as_str() {
        Some(s) if !s.is_empty() => decrypt_text(s, key),
        _ => Ok(String::new()),
    }
}

/// One credential, decrypted.
pub fn decrypt(c: &Value, key: &SymmetricCryptoKey) -> anyhow::Result<Passkey> {
    let t = |k: &str| text(field(c, k), key);
    let credential_id = t("credentialId")?;
    if credential_id.is_empty() {
        anyhow::bail!("a passkey without a credential id");
    }
    let alg = t("keyAlgorithm")?;
    if !alg.is_empty() && alg != "ECDSA" {
        anyhow::bail!("a passkey with key algorithm {alg}");
    }
    Ok(Passkey {
        credential_id,
        rp_id: t("rpId")?,
        rp_name: t("rpName")?,
        user_handle: t("userHandle")?,
        user_name: t("userName")?,
        user_display_name: t("userDisplayName")?,
        counter: t("counter")?.trim().parse().unwrap_or(0),
        discoverable: t("discoverable")?.trim().eq_ignore_ascii_case("true"),
        key_value: Secret::text(t("keyValue")?),
        creation_date: str_field(c, "creationDate").unwrap_or_default(),
    })
}

/// A login's passkeys; ones that do not decrypt are left out.
pub fn decrypt_all(login: &Value, key: &SymmetricCryptoKey) -> Vec<Passkey> {
    field(login, "fido2Credentials")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| decrypt(c, key).ok())
        .collect()
}

/// The credential id of a stored entry (to find the one to replace).
pub fn credential_id(c: &Value, key: &SymmetricCryptoKey) -> Option<String> {
    text(field(c, "credentialId"), key)
        .ok()
        .filter(|s| !s.is_empty())
}

/// One credential, encrypted for the wire.
pub fn encrypt(p: &Passkey, key: &SymmetricCryptoKey) -> anyhow::Result<Value> {
    let e = |s: &str| encrypt_text(s, key);
    let opt = |s: &str| -> anyhow::Result<Value> {
        Ok(if s.is_empty() {
            Value::Null
        } else {
            Value::String(e(s)?)
        })
    };
    Ok(json!({
        "credentialId": e(&p.credential_id)?,
        "keyType": e("public-key")?,
        "keyAlgorithm": e("ECDSA")?,
        "keyCurve": e("P-256")?,
        "keyValue": e(p.key_value.expose())?,
        "rpId": e(&p.rp_id)?,
        "userHandle": opt(&p.user_handle)?,
        "userName": opt(&p.user_name)?,
        "counter": e(&p.counter.to_string())?,
        "rpName": opt(&p.rp_name)?,
        "userDisplayName": opt(&p.user_display_name)?,
        "discoverable": e(if p.discoverable { "true" } else { "false" })?,
        "creationDate": p.creation_date,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bitwarden_crypto::SymmetricKeyAlgorithm;

    fn sample() -> Passkey {
        Passkey {
            credential_id: "e46f1caf-352d-4ebf-bf4c-110caf109399".into(),
            rp_id: "example.org".into(),
            rp_name: "Example".into(),
            user_handle: "AQID".into(),
            user_name: "alice".into(),
            user_display_name: String::new(),
            counter: 7,
            discoverable: true,
            key_value: Secret::text("PKCS8".into()),
            creation_date: "2026-11-23T10:00:00.000Z".into(),
        }
    }

    #[test]
    fn round_trip_and_wire_shape() {
        let key = SymmetricCryptoKey::make(SymmetricKeyAlgorithm::Aes256CbcHmac);
        let v = encrypt(&sample(), &key).unwrap();
        // Every field an EncString, except the date (and empty optionals).
        assert!(v["keyValue"].as_str().unwrap().starts_with("2."));
        assert!(v["counter"].as_str().unwrap().starts_with("2."));
        assert!(v["userDisplayName"].is_null());
        assert_eq!(v["creationDate"], "2026-11-23T10:00:00.000Z");
        assert!(!v.to_string().contains("PKCS8"));
        let p = decrypt(&v, &key).unwrap();
        assert_eq!(p.credential_id, sample().credential_id);
        assert_eq!((p.counter, p.discoverable), (7, true));
        assert_eq!(p.key_value.expose(), "PKCS8");
        assert_eq!(p.user_handle, "AQID");
        assert_eq!(p.user_display_name, "");
        assert_eq!(
            credential_id(&v, &key).as_deref(),
            Some(p.credential_id.as_str())
        );
        let login = json!({"fido2Credentials": [v, {"credentialId": "junk"}]});
        assert_eq!(decrypt_all(&login, &key).len(), 1, "a bad one is skipped");
        assert!(decrypt_all(&json!({"fido2Credentials": null}), &key).is_empty());
    }
}
