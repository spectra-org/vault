//! An unlocked Bitwarden account (105): the user key, the private key and
//! the access token in memory; syncs with the refresh token (kept wrapped
//! by the user key in the record).

use anyhow::{Context, anyhow};
use bitwarden_crypto::{PrivateKey, SymmetricCryptoKey};
use serde_json::Value;

use super::ciphers::{self, Keys};
use super::http::{self, Api, CLIENT_ID, str_field};
use super::keys;
use crate::secret::Secret;
use crate::vault::item::Item;
use crate::vault::provider::{AccountRecord, Session};

pub struct BwSession {
    pub api: Api,
    pub user: SymmetricCryptoKey,
    pub private: Option<PrivateKey>,
    pub access: Option<Secret>,
}

impl BwSession {
    pub(super) fn refresh(&mut self, rec: &mut AccountRecord) -> anyhow::Result<()> {
        let wrapped = rec
            .refresh
            .clone()
            .ok_or_else(|| anyhow!("signed out: log in again"))?;
        let token =
            Secret::text(keys::decrypt_text(&wrapped, &self.user).context("refresh token")?);
        let (s, v) = self.api.identity_form(
            "/connect/token",
            &[
                ("grant_type", "refresh_token"),
                ("client_id", CLIENT_ID),
                ("refresh_token", token.expose()),
            ],
        )?;
        if s == 400 || s == 401 {
            return Err(anyhow!("signed out by the server: log in again"));
        }
        http::ok(s, &v, "refreshing the session")?;
        let access = str_field(&v, "access_token").ok_or_else(|| anyhow!("no access token"))?;
        self.access = Some(Secret::text(access));
        if let Some(r) = str_field(&v, "refresh_token") {
            rec.refresh = Some(keys::encrypt_text(&r, &self.user)?);
        }
        Ok(())
    }

    fn get_sync(&self) -> anyhow::Result<(u16, Value)> {
        let t = self.access.as_ref().map_or("", |s| s.expose());
        self.api.get("/sync?excludeDomains=true", t)
    }
}

impl Session for BwSession {
    fn items(&self, cache: &str) -> anyhow::Result<Vec<Item>> {
        let v: Value = serde_json::from_str(cache).context("the cached vault")?;
        let orgs = keys::org_keys(&v, self.private.as_ref());
        let (items, bad) = ciphers::items(
            &v,
            &Keys {
                user: &self.user,
                orgs: &orgs,
            },
        );
        if bad > 0 {
            eprintln!("vault: {bad} item(s) did not decrypt");
        }
        Ok(items)
    }

    fn sync(&mut self, rec: &mut AccountRecord) -> anyhow::Result<String> {
        if self.access.is_none() {
            self.refresh(rec)?;
        }
        let (mut s, mut v) = self.get_sync()?;
        if s == 401 {
            self.refresh(rec)?;
            (s, v) = self.get_sync()?;
        }
        http::ok(s, &v, "sync")?;
        Ok(v.to_string())
    }

    fn user_key(&self) -> Secret {
        keys::key_to_b64(&self.user)
    }

    fn wrap_pin(&self, rec: &AccountRecord, pin: &Secret) -> anyhow::Result<String> {
        let pk = keys::pin_key(pin, &rec.email, &rec.kdf)?;
        keys::wrap_with_pin(&self.user, &pk)
    }

    fn save_passkey(
        &mut self,
        rec: &mut AccountRecord,
        cache: &str,
        w: &crate::vault::passkey::PasskeyWrite,
    ) -> anyhow::Result<()> {
        self.write_passkey(rec, cache, w)
    }

    fn groups(&self, cache: &str) -> Vec<crate::vault::library::GroupRaw> {
        let Ok(v) = serde_json::from_str::<Value>(cache) else {
            return Vec::new();
        };
        let orgs = keys::org_keys(&v, self.private.as_ref());
        ciphers::groups(
            &v,
            &Keys {
                user: &self.user,
                orgs: &orgs,
            },
        )
    }

    fn write(
        &mut self,
        rec: &mut AccountRecord,
        cache: &str,
        w: &crate::vault::write::ItemWrite,
    ) -> anyhow::Result<String> {
        self.write_item(rec, cache, w)
    }
}
