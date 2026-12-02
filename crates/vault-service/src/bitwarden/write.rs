//! Changing items on Bitwarden (the Passwords app). An edit
//! sends the cipher as synced back whole (`PUT /api/ciphers/{id}`, every
//! field left alone still the EncString it was, `lastKnownRevisionDate`
//! set) with only the changed fields encrypted anew under the item's key;
//! a changed password goes into `passwordHistory` (newest first, five
//! kept, as Bitwarden's clients). A new login or note is `POST
//! /api/ciphers` under the user key. Deleted: `PUT …/delete` (the trash),
//! `PUT …/restore`, `DELETE …` (for good).

use anyhow::{Context, anyhow};
use bitwarden_crypto::SymmetricCryptoKey;
use serde_json::{Map, Value, json};
use spectra_vault_core::model::ItemKind;

use super::ciphers::{Keys, item_key};
use super::http::{self, field, str_field};
use super::keys::{self, decrypt_text, encrypt_text};
use super::save::update_body;
use super::session::BwSession;
use crate::vault::passkey::now_rfc3339;
use crate::vault::provider::AccountRecord;
use crate::vault::write::{ItemChange, ItemWrite};

/// Bitwarden's clients keep this many earlier passwords.
const HISTORY: usize = 5;

fn enc_or_null(s: &str, key: &SymmetricCryptoKey) -> anyhow::Result<Value> {
    Ok(if s.is_empty() {
        Value::Null
    } else {
        Value::String(encrypt_text(s, key)?)
    })
}

fn find<'a>(sync: &'a Value, id: &str) -> Option<&'a Value> {
    field(sync, "ciphers")
        .as_array()?
        .iter()
        .find(|c| str_field(c, "id").as_deref() == Some(id))
}

/// The links as Bitwarden's `uris`.
fn uris(links: &[(String, Option<u8>)], key: &SymmetricCryptoKey) -> anyhow::Result<Value> {
    links
        .iter()
        .map(|(u, m)| Ok(json!({"uri": encrypt_text(u, key)?, "match": m})))
        .collect::<anyhow::Result<Vec<Value>>>()
        .map(Value::Array)
}

/// Applies the change's fields to a cipher request body `b` (its `login`
/// object already there for logins). `old_password`: the current one, for
/// the history.
fn apply(
    b: &mut Map<String, Value>,
    c: &ItemChange,
    key: &SymmetricCryptoKey,
    old_password: Option<String>,
) -> anyhow::Result<()> {
    if let Some(n) = &c.name {
        b.insert("name".into(), Value::String(encrypt_text(n, key)?));
    }
    if let Some(n) = &c.notes {
        b.insert("notes".into(), enc_or_null(n.expose(), key)?);
    }
    if let Some(f) = c.favorite {
        b.insert("favorite".into(), Value::Bool(f));
    }
    if let Some(f) = &c.folder {
        let v = if f.is_empty() {
            Value::Null
        } else {
            Value::String(f.clone())
        };
        b.insert("folderId".into(), v);
    }
    let is_login = b.get("type").and_then(Value::as_u64) == Some(1);
    if !is_login {
        return Ok(());
    }
    let mut login = b
        .get("login")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(u) = &c.username {
        login.insert("username".into(), enc_or_null(u, key)?);
    }
    if let Some(t) = &c.totp {
        login.insert("totp".into(), enc_or_null(t.expose(), key)?);
    }
    if let Some(l) = &c.links {
        login.insert("uris".into(), uris(l, key)?);
    }
    if let Some(p) = &c.password {
        let old = old_password.unwrap_or_default();
        if old != p.expose() {
            login.insert("password".into(), enc_or_null(p.expose(), key)?);
            let now = now_rfc3339();
            login.insert("passwordRevisionDate".into(), Value::String(now.clone()));
            if !old.is_empty() {
                let mut h: Vec<Value> = b
                    .get("passwordHistory")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                h.insert(
                    0,
                    json!({"password": encrypt_text(&old, key)?, "lastUsedDate": now}),
                );
                h.truncate(HISTORY);
                b.insert("passwordHistory".into(), Value::Array(h));
            }
        }
    }
    b.insert("login".into(), Value::Object(login));
    Ok(())
}

/// The POST body for a new login or note under `key`.
pub fn new_body(c: &ItemChange, key: &SymmetricCryptoKey) -> anyhow::Result<Value> {
    c.check_new()?;
    let mut b = Map::new();
    let kind = if c.kind == ItemKind::Note { 2 } else { 1 };
    b.insert("type".into(), json!(kind));
    for k in ["notes", "folderId", "organizationId", "key"] {
        b.insert(k.into(), Value::Null);
    }
    b.insert("favorite".into(), json!(false));
    b.insert("reprompt".into(), json!(0));
    if kind == 2 {
        b.insert("secureNote".into(), json!({"type": 0}));
    } else {
        b.insert(
            "login".into(),
            json!({"username": null, "password": null, "totp": null, "uris": []}),
        );
    }
    apply(&mut b, c, key, None)?;
    Ok(Value::Object(b))
}

/// The PUT body for `cipher` (as synced) with the change applied.
pub fn edit_body(
    cipher: &Value,
    c: &ItemChange,
    key: &SymmetricCryptoKey,
    user_id: Option<&str>,
) -> anyhow::Result<Value> {
    let login = field(cipher, "login");
    let creds = field(login, "fido2Credentials")
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut b = match update_body(cipher, creds, user_id) {
        Value::Object(o) => o,
        _ => Map::new(),
    };
    if field(cipher, "type").as_u64() != Some(1) {
        b.remove("login");
    }
    let old = match field(login, "password").as_str() {
        Some(s) if !s.is_empty() => Some(decrypt_text(s, key)?),
        _ => None,
    };
    apply(&mut b, c, key, old)?;
    Ok(Value::Object(b))
}

impl BwSession {
    pub(super) fn write_item(
        &mut self,
        rec: &mut AccountRecord,
        cache: &str,
        w: &ItemWrite,
    ) -> anyhow::Result<String> {
        let sync: Value = serde_json::from_str(cache).context("the cached vault")?;
        let user_id = str_field(field(&sync, "profile"), "id");
        let (method, path, body, what) = match w {
            ItemWrite::Save(c) => match &c.id {
                None => {
                    let mut b = new_body(c, &self.user)?;
                    if let Some(u) = &user_id {
                        b["encryptedFor"] = Value::String(u.clone());
                    }
                    let (s, v) = self.send_authed(rec, "POST", "/ciphers", &b)?;
                    http::ok(s, &v, "saving the item")?;
                    return str_field(&v, "id").ok_or_else(|| anyhow!("the server gave no id"));
                }
                Some(id) => {
                    let cipher =
                        find(&sync, id).ok_or_else(|| anyhow!("no such item (sync first)"))?;
                    anyhow::ensure!(
                        field(cipher, "edit").as_bool().unwrap_or(true),
                        "this item is read-only for you"
                    );
                    let orgs = keys::org_keys(&sync, self.private.as_ref());
                    let key = item_key(
                        cipher,
                        &Keys {
                            user: &self.user,
                            orgs: &orgs,
                        },
                    )?;
                    let b = edit_body(cipher, c, &key, user_id.as_deref())?;
                    ("PUT", format!("/ciphers/{id}"), b, "saving the item")
                }
            },
            ItemWrite::Delete(id) => (
                "PUT",
                format!("/ciphers/{id}/delete"),
                json!({}),
                "deleting",
            ),
            ItemWrite::Restore(id) => (
                "PUT",
                format!("/ciphers/{id}/restore"),
                json!({}),
                "restoring",
            ),
            ItemWrite::Purge(id) => (
                "DELETE",
                format!("/ciphers/{id}"),
                json!({}),
                "deleting for good",
            ),
        };
        let (s, v) = self.send_authed(rec, method, &path, &body)?;
        if s == 400
            && http::error_text(s, &v)
                .to_lowercase()
                .contains("out of date")
        {
            return Err(anyhow!(
                "changed elsewhere meanwhile: synced now, try again"
            ));
        }
        http::ok(s, &v, what)?;
        Ok(match w {
            ItemWrite::Save(c) => c.id.clone().unwrap_or_default(),
            ItemWrite::Delete(id) | ItemWrite::Restore(id) | ItemWrite::Purge(id) => id.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::Secret;
    use bitwarden_crypto::{SymmetricCryptoKey, SymmetricKeyAlgorithm};

    fn key() -> SymmetricCryptoKey {
        SymmetricCryptoKey::make(SymmetricKeyAlgorithm::Aes256CbcHmac)
    }

    #[test]
    fn edit_keeps_the_rest_and_moves_the_old_password_to_history() {
        let k = key();
        let e = |s: &str| encrypt_text(s, &k).unwrap();
        let cipher = json!({
            "id": "c1", "type": 1, "name": e("GitHub"), "favorite": false,
            "revisionDate": "2026-11-01T00:00:00Z", "notes": e("n"),
            "login": {"username": e("alice"), "password": e("old-pw"), "uris": [],
                      "fido2Credentials": [{"keep": 1}]},
        });
        let c = ItemChange {
            id: Some("c1".into()),
            password: Some(Secret::text("new-pw".into())),
            favorite: Some(true),
            links: Some(vec![("https://github.com".into(), Some(1))]),
            ..Default::default()
        };
        let b = edit_body(&cipher, &c, &k, Some("u1")).unwrap();
        assert_eq!(b["name"], cipher["name"], "untouched fields stay as synced");
        assert_eq!(b["login"]["username"], cipher["login"]["username"]);
        assert_eq!(b["favorite"], true);
        assert_eq!(b["lastKnownRevisionDate"], "2026-11-01T00:00:00Z");
        assert_eq!(b["login"]["fido2Credentials"], json!([{"keep": 1}]));
        let dec = |v: &Value| decrypt_text(v.as_str().unwrap(), &k).unwrap();
        assert_eq!(dec(&b["login"]["password"]), "new-pw");
        assert_eq!(dec(&b["passwordHistory"][0]["password"]), "old-pw");
        assert_eq!(dec(&b["login"]["uris"][0]["uri"]), "https://github.com");
        assert_eq!(b["login"]["uris"][0]["match"], 1);
        assert!(b["login"]["passwordRevisionDate"].is_string());
    }

    #[test]
    fn same_password_adds_no_history_and_notes_clear() {
        let k = key();
        let cipher = json!({"id": "c1", "type": 2, "name": encrypt_text("x", &k).unwrap(),
                            "notes": encrypt_text("secret", &k).unwrap(), "secureNote": {"type": 0}});
        let c = ItemChange {
            notes: Some(Secret::text(String::new())),
            ..Default::default()
        };
        let b = edit_body(&cipher, &c, &k, None).unwrap();
        assert!(b["notes"].is_null());
        assert!(b.get("login").is_none());
        assert_eq!(b["secureNote"], json!({"type": 0}));
    }

    #[test]
    fn new_items() {
        let k = key();
        let c = ItemChange {
            kind: ItemKind::Login,
            name: Some("Router".into()),
            username: Some("admin".into()),
            password: Some(Secret::text("pw".into())),
            ..Default::default()
        };
        let b = new_body(&c, &k).unwrap();
        assert_eq!(b["type"], 1);
        assert!(b.get("passwordHistory").is_none());
        assert_eq!(
            decrypt_text(b["login"]["password"].as_str().unwrap(), &k).unwrap(),
            "pw"
        );
        let c = ItemChange {
            kind: ItemKind::Card,
            name: Some("x".into()),
            ..Default::default()
        };
        assert!(new_body(&c, &k).is_err());
        let c = ItemChange {
            kind: ItemKind::Note,
            ..Default::default()
        };
        assert!(new_body(&c, &k).is_err(), "needs a name");
    }
}
