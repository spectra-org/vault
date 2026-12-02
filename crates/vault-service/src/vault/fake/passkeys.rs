//! The fake provider's passkeys (105 phase 3): plain JSON on a fake item
//! (`"passkeys": [{"credential_id": …, "rp_id": …, "key_value": …}]`), and
//! writing one into the fake server's items.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::secret::Secret;
use crate::vault::passkey::{Passkey, PasskeyWrite};

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct FakePasskey {
    pub credential_id: String,
    pub rp_id: String,
    pub rp_name: String,
    pub user_handle: String,
    pub user_name: String,
    pub counter: u32,
    pub discoverable: bool,
    pub key_value: String,
}

impl From<FakePasskey> for Passkey {
    fn from(f: FakePasskey) -> Self {
        Passkey {
            credential_id: f.credential_id,
            rp_id: f.rp_id,
            rp_name: f.rp_name,
            user_handle: f.user_handle,
            user_name: f.user_name,
            user_display_name: String::new(),
            counter: f.counter,
            discoverable: f.discoverable,
            key_value: Secret::text(f.key_value),
            creation_date: String::new(),
        }
    }
}

fn plain(p: &Passkey) -> Value {
    serde_json::to_value(FakePasskey {
        credential_id: p.credential_id.clone(),
        rp_id: p.rp_id.clone(),
        rp_name: p.rp_name.clone(),
        user_handle: p.user_handle.clone(),
        user_name: p.user_name.clone(),
        counter: p.counter,
        discoverable: p.discoverable,
        key_value: p.key_value.expose().to_string(),
    })
    .unwrap_or(Value::Null)
}

/// The items JSON with `w` written in (a new login gets id `pk<n>`).
pub fn write(items: &str, w: &PasskeyWrite) -> anyhow::Result<String> {
    let mut v: Vec<Value> = serde_json::from_str(items)?;
    let p = &w.passkey;
    match &w.item {
        Some(id) => {
            let item = v
                .iter_mut()
                .find(|i| i["id"].as_str() == Some(id))
                .ok_or_else(|| anyhow::anyhow!("no such login"))?;
            let mut list: Vec<Value> = if w.replace_all {
                Vec::new()
            } else {
                item["passkeys"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|x| x["credential_id"].as_str() != Some(&p.credential_id))
                    .collect()
            };
            list.push(plain(p));
            item["passkeys"] = Value::Array(list);
        }
        None => {
            let id = format!("pk{}", v.len() + 1);
            v.push(json!({
                "id": id, "name": if p.rp_name.is_empty() { &p.rp_id } else { &p.rp_name },
                "username": p.user_name, "uris": [format!("https://{}", p.rp_id)],
                "passkeys": [plain(p)],
            }));
        }
    }
    Ok(serde_json::to_string(&v)?)
}
