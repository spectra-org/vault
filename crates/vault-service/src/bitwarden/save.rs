//! Writing a passkey to Bitwarden (105 phase 3): the login's cipher from
//! the cached sync goes back whole (`PUT /api/ciphers/{id}`, every field
//! still the EncString it was, `lastKnownRevisionDate` set), with only its
//! `fido2Credentials` changed; or a new login (`POST /api/ciphers`, name
//! the RP's name, URI `https://<rpId>`, under the user key).

use anyhow::{Context, anyhow};
use serde_json::{Map, Value, json};

use super::ciphers::{Keys, item_key};
use super::http::{self, field, str_field};
use super::keys::{self, encrypt_text};
use super::passkeys;
use super::session::BwSession;
use crate::vault::passkey::PasskeyWrite;
use crate::vault::provider::AccountRecord;

/// The cipher request fields copied from a cipher as synced.
const KEEP: [&str; 15] = [
    "type",
    "organizationId",
    "folderId",
    "favorite",
    "reprompt",
    "name",
    "notes",
    "fields",
    "login",
    "card",
    "identity",
    "secureNote",
    "sshKey",
    "passwordHistory",
    "key",
];

/// A JSON object with `name` set, any older spelling of it removed.
fn set(o: &mut Map<String, Value>, name: &str, v: Value) {
    o.retain(|k, _| !k.eq_ignore_ascii_case(name));
    o.insert(name.to_string(), v);
}

/// The PUT body for `cipher` with its login's passkeys replaced by `creds`.
pub fn update_body(cipher: &Value, creds: Vec<Value>, user_id: Option<&str>) -> Value {
    let mut out = Map::new();
    for k in KEEP {
        let v = field(cipher, k);
        if !v.is_null() {
            out.insert(k.to_string(), v.clone());
        }
    }
    let mut login = field(cipher, "login")
        .as_object()
        .cloned()
        .unwrap_or_default();
    set(&mut login, "fido2Credentials", Value::Array(creds));
    out.insert("login".into(), Value::Object(login));
    if let Some(r) = str_field(cipher, "revisionDate") {
        out.insert("lastKnownRevisionDate".into(), Value::String(r));
    }
    if let Some(u) = user_id {
        out.insert("encryptedFor".into(), Value::String(u.to_string()));
    }
    Value::Object(out)
}

fn find<'a>(sync: &'a Value, id: &str) -> Option<&'a Value> {
    field(sync, "ciphers")
        .as_array()?
        .iter()
        .find(|c| str_field(c, "id").as_deref() == Some(id))
}

impl BwSession {
    pub(super) fn send_authed(
        &mut self,
        rec: &mut AccountRecord,
        method: &str,
        path: &str,
        body: &Value,
    ) -> anyhow::Result<(u16, Value)> {
        if self.access.is_none() {
            self.refresh(rec)?;
        }
        let token = |s: &Self| {
            s.access
                .as_ref()
                .map_or(String::new(), |t| t.expose().into())
        };
        let mut r = self.api.send(method, path, &token(self), body)?;
        if r.0 == 401 {
            self.refresh(rec)?;
            r = self.api.send(method, path, &token(self), body)?;
        }
        Ok(r)
    }

    pub(super) fn write_passkey(
        &mut self,
        rec: &mut AccountRecord,
        cache: &str,
        w: &PasskeyWrite,
    ) -> anyhow::Result<()> {
        let sync: Value = serde_json::from_str(cache).context("the cached vault")?;
        let user_id = str_field(field(&sync, "profile"), "id");
        let Some(item) = &w.item else {
            let e = |s: &str| encrypt_text(s, &self.user);
            let p = &w.passkey;
            let name = if p.rp_name.is_empty() {
                &p.rp_id
            } else {
                &p.rp_name
            };
            let username = if p.user_name.is_empty() {
                Value::Null
            } else {
                Value::String(e(&p.user_name)?)
            };
            let mut body = json!({
                "type": 1, "name": e(name)?, "notes": null, "favorite": false,
                "folderId": null, "organizationId": null, "key": null, "reprompt": 0,
                "login": {
                    "username": username, "password": null, "totp": null,
                    "uris": [{"uri": e(&format!("https://{}", p.rp_id))?, "match": null}],
                    "fido2Credentials": [passkeys::encrypt(p, &self.user)?],
                },
            });
            if let Some(u) = &user_id {
                body["encryptedFor"] = Value::String(u.clone());
            }
            let (s, v) = self.send_authed(rec, "POST", "/ciphers", &body)?;
            return http::ok(s, &v, "saving the passkey");
        };
        let cipher = find(&sync, item).ok_or_else(|| anyhow!("no such login (sync first)"))?;
        let orgs = keys::org_keys(&sync, self.private.as_ref());
        let key = item_key(
            cipher,
            &Keys {
                user: &self.user,
                orgs: &orgs,
            },
        )?;
        let mut creds: Vec<Value> = Vec::new();
        if !w.replace_all {
            let existing = field(field(cipher, "login"), "fido2Credentials");
            creds.extend(
                existing
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|c| {
                        passkeys::credential_id(c, &key).as_deref()
                            != Some(w.passkey.credential_id.as_str())
                    })
                    .cloned(),
            );
        }
        creds.push(passkeys::encrypt(&w.passkey, &key)?);
        let body = update_body(cipher, creds, user_id.as_deref());
        let (s, v) = self.send_authed(rec, "PUT", &format!("/ciphers/{item}"), &body)?;
        http::ok(s, &v, "saving the passkey")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_keeps_every_field_and_sets_the_revision() {
        let c = json!({
            "id": "c1", "type": 1, "Name": "2.n", "notes": null, "favorite": true,
            "key": "2.k", "revisionDate": "2026-11-01T00:00:00Z", "object": "cipherDetails",
            "login": {"username": "2.u", "uris": [{"uri": "2.x", "match": null}], "Fido2Credentials": [{"old": 1}]},
        });
        let b = update_body(&c, vec![json!({"new": 1})], Some("u1"));
        assert_eq!(b["name"], "2.n");
        assert_eq!(b["favorite"], true);
        assert_eq!(b["key"], "2.k");
        assert_eq!(b["lastKnownRevisionDate"], "2026-11-01T00:00:00Z");
        assert_eq!(b["encryptedFor"], "u1");
        assert_eq!(b["login"]["username"], "2.u");
        assert_eq!(b["login"]["fido2Credentials"], json!([{"new": 1}]));
        assert!(b["login"].get("Fido2Credentials").is_none());
        assert!(b.get("object").is_none() && b.get("id").is_none());
    }
}
