//! A fake provider (105) for tests and the gallery: no crypto, no network.
//! Its "server" holds each email's password and items (plain JSON); a
//! record's `user_key` is `pw:<password>`, a PIN wrap `pin:<pin>`, the user
//! key `key:<email>`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, bail};
use serde::Deserialize;
use spectra_vault_core::model::ItemKind;

use super::item::Item;
use super::provider::{
    AccountRecord, Factor, LoginOutcome, LoginRequest, Proof, Session, VaultProvider,
};
use crate::secret::Secret;

mod passkeys;
mod write;

#[derive(Deserialize, Default)]
#[serde(default)]
struct FakeItem {
    id: String,
    name: String,
    kind: Option<ItemKind>,
    username: String,
    password: String,
    totp: String,
    uris: Vec<String>,
    ssh_private: String,
    ssh_public: String,
    passkeys: Vec<passkeys::FakePasskey>,
    notes: String,
    favorite: bool,
    folder: String,
    deleted: String,
    history: Vec<FakeHistory>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FakeHistory {
    date: String,
    password: String,
}

pub fn parse_items(text: &str) -> anyhow::Result<Vec<Item>> {
    let v: Vec<FakeItem> = serde_json::from_str(text)?;
    let opt = |s: String| (!s.is_empty()).then(|| Secret::text(s));
    Ok(v.into_iter()
        .map(|f| Item {
            id: f.id,
            name: f.name,
            kind: f.kind.unwrap_or_default(),
            username: f.username,
            password: opt(f.password),
            totp: opt(f.totp),
            uris: f.uris,
            ssh_private: opt(f.ssh_private),
            ssh_public: f.ssh_public,
            passkeys: f.passkeys.into_iter().map(Into::into).collect(),
            notes: opt(f.notes),
            favorite: f.favorite,
            folder: f.folder,
            deleted: f.deleted,
            history: f
                .history
                .into_iter()
                .map(|h| (h.date, Secret::text(h.password)))
                .collect(),
            editable: true,
            ..Default::default()
        })
        .collect())
}

#[derive(Default)]
pub struct Server {
    /// email → (password, items JSON, 2FA code needed)
    pub users: HashMap<String, (String, String, Option<String>)>,
    pub syncs: usize,
    pub offline: bool,
}

#[derive(Clone, Default)]
pub struct FakeProvider {
    pub server: Arc<Mutex<Server>>,
}

impl FakeProvider {
    pub fn with_user(self, email: &str, password: &str, items: &str) -> Self {
        self.server
            .lock()
            .unwrap()
            .users
            .insert(email.into(), (password.into(), items.into(), None));
        self
    }
}

struct FakeSession {
    email: String,
    server: Arc<Mutex<Server>>,
}

impl Session for FakeSession {
    fn items(&self, cache: &str) -> anyhow::Result<Vec<Item>> {
        parse_items(cache)
    }

    fn sync(&mut self, _rec: &mut AccountRecord) -> anyhow::Result<String> {
        let mut s = self.server.lock().unwrap();
        if s.offline {
            bail!("network: offline");
        }
        s.syncs += 1;
        Ok(s.users
            .get(&self.email)
            .map(|u| u.1.clone())
            .unwrap_or_else(|| "[]".into()))
    }

    fn user_key(&self) -> Secret {
        Secret::text(format!("key:{}", self.email))
    }

    fn wrap_pin(&self, _rec: &AccountRecord, pin: &Secret) -> anyhow::Result<String> {
        Ok(format!("pin:{}", pin.expose()))
    }

    fn save_passkey(
        &mut self,
        _rec: &mut AccountRecord,
        _cache: &str,
        w: &super::passkey::PasskeyWrite,
    ) -> anyhow::Result<()> {
        let mut s = self.server.lock().unwrap();
        if s.offline {
            bail!("network: offline");
        }
        let user = s
            .users
            .get_mut(&self.email)
            .ok_or_else(|| anyhow!("no such user"))?;
        user.1 = passkeys::write(&user.1, w)?;
        Ok(())
    }

    fn write(
        &mut self,
        _rec: &mut AccountRecord,
        _cache: &str,
        w: &super::write::ItemWrite,
    ) -> anyhow::Result<String> {
        let mut s = self.server.lock().unwrap();
        if s.offline {
            bail!("network: offline");
        }
        let user = s
            .users
            .get_mut(&self.email)
            .ok_or_else(|| anyhow!("no such user"))?;
        let (items, id) = write::write(&user.1, w)?;
        user.1 = items;
        Ok(id)
    }
}

impl VaultProvider for FakeProvider {
    fn login(&self, req: &LoginRequest) -> anyhow::Result<LoginOutcome> {
        let s = self.server.lock().unwrap();
        let (pw, _, code) = s
            .users
            .get(&req.email)
            .ok_or_else(|| anyhow!("login: unknown user (400)"))?;
        if pw != req.password.expose() {
            bail!("login: Username or password is incorrect. Try again (400)");
        }
        if let Some(c) = code {
            match &req.factor {
                Some((Factor::Authenticator, given)) if given == c => {}
                _ => return Ok(LoginOutcome::SecondFactor(vec![Factor::Authenticator])),
            }
        }
        let rec = AccountRecord {
            name: req.name.clone(),
            server: req.server.clone(),
            email: req.email.clone(),
            user_key: format!("pw:{pw}"),
            device_id: req.device_id.clone(),
            refresh: Some("r".into()),
            ..Default::default()
        };
        Ok(LoginOutcome::Done(
            Box::new(rec),
            Box::new(FakeSession {
                email: req.email.clone(),
                server: self.server.clone(),
            }),
        ))
    }

    fn send_email_code(&self, _req: &LoginRequest) -> anyhow::Result<()> {
        Ok(())
    }

    fn unlock(&self, rec: &AccountRecord, proof: Proof) -> anyhow::Result<Box<dyn Session>> {
        let ok = match proof {
            Proof::Password(p) => rec.user_key == format!("pw:{}", p.expose()),
            Proof::Pin(p) => rec.pin.as_deref() == Some(&format!("pin:{}", p.expose())),
            Proof::UserKey(k) => k.expose() == format!("key:{}", rec.email),
        };
        if !ok {
            bail!(match proof {
                Proof::Pin(_) => "wrong PIN",
                _ => "wrong master password",
            });
        }
        Ok(Box::new(FakeSession {
            email: rec.email.clone(),
            server: self.server.clone(),
        }))
    }
}
