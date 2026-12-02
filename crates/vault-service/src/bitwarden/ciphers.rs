//! Bitwarden ciphers (105) → items: a sync's `ciphers` decrypted with the
//! user key, an organisation's key, or the item's own key wrapped by
//! either. Deleted (trashed) items come too, marked (the Passwords app
//! shows them under Deleted; nothing else uses them); an item that does not
//! decrypt is skipped and counted (never its content in a log).

use bitwarden_crypto::SymmetricCryptoKey;
use serde_json::Value;
use spectra_vault_core::model::ItemKind;

use super::http::{field, str_field};
use super::keys::{decrypt_bytes, decrypt_text, key_from_bytes};
use crate::secret::Secret;
use crate::vault::item::Item;

pub struct Keys<'a> {
    pub user: &'a SymmetricCryptoKey,
    pub orgs: &'a [(String, SymmetricCryptoKey)],
}

pub(super) fn item_key(c: &Value, k: &Keys) -> anyhow::Result<SymmetricCryptoKey> {
    let outer = match str_field(c, "organizationId") {
        Some(org) => k
            .orgs
            .iter()
            .find(|(id, _)| *id == org)
            .map(|(_, key)| key.clone())
            .ok_or_else(|| anyhow::anyhow!("no key for its organisation"))?,
        None => k.user.clone(),
    };
    match str_field(c, "key") {
        Some(wrapped) => key_from_bytes(decrypt_bytes(&wrapped, &outer)?),
        None => Ok(outer),
    }
}

fn one(c: &Value, k: &Keys) -> anyhow::Result<Option<Item>> {
    let key = item_key(c, k)?;
    let text = |v: &Value| -> anyhow::Result<String> {
        match v.as_str() {
            Some(s) if !s.is_empty() => decrypt_text(s, &key),
            _ => Ok(String::new()),
        }
    };
    let secret = |v: &Value| -> anyhow::Result<Option<Secret>> {
        let t = text(v)?;
        Ok((!t.is_empty()).then(|| Secret::text(t)))
    };
    let kind = match field(c, "type").as_u64() {
        Some(1) => ItemKind::Login,
        Some(2) => ItemKind::Note,
        Some(3) => ItemKind::Card,
        Some(4) => ItemKind::Identity,
        Some(5) => ItemKind::SshKey,
        _ => return Ok(None),
    };
    let mut item = Item {
        id: str_field(c, "id").unwrap_or_default(),
        name: text(field(c, "name"))?,
        kind,
        favorite: field(c, "favorite").as_bool().unwrap_or(false),
        notes: secret(field(c, "notes"))?,
        folder: str_field(c, "folderId").unwrap_or_default(),
        collections: field(c, "collectionIds")
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        deleted: str_field(c, "deletedDate").unwrap_or_default(),
        created: str_field(c, "creationDate").unwrap_or_default(),
        revised: str_field(c, "revisionDate").unwrap_or_default(),
        editable: field(c, "edit").as_bool().unwrap_or(true),
        ..Default::default()
    };
    for h in field(c, "passwordHistory").as_array().into_iter().flatten() {
        let pw = text(field(h, "password"))?;
        if !pw.is_empty() {
            let date = str_field(h, "lastUsedDate").unwrap_or_default();
            item.history.push((date, Secret::text(pw)));
        }
    }
    item.history.sort_by(|a, b| b.0.cmp(&a.0));
    match kind {
        ItemKind::Login => {
            let l = field(c, "login");
            item.username = text(field(l, "username"))?;
            item.password = secret(field(l, "password"))?;
            item.totp = secret(field(l, "totp"))?;
            item.passkeys = super::passkeys::decrypt_all(l, &key);
            item.password_changed = str_field(l, "passwordRevisionDate").unwrap_or_default();
            if let Some(uris) = field(l, "uris").as_array() {
                for u in uris {
                    let t = text(field(u, "uri"))?;
                    if !t.is_empty() {
                        item.uris.push(t);
                        item.rules
                            .push(field(u, "match").as_u64().map(|n| n.min(255) as u8));
                    }
                }
            }
        }
        ItemKind::Card => {
            let cd = field(c, "card");
            item.card_brand = text(field(cd, "brand"))?;
            item.card_number = secret(field(cd, "number"))?;
            item.card_code = secret(field(cd, "code"))?;
        }
        ItemKind::Identity => {
            item.username = text(field(field(c, "identity"), "username"))?;
        }
        ItemKind::SshKey => {
            let s = field(c, "sshKey");
            item.ssh_private = secret(field(s, "privateKey"))?;
            item.ssh_public = text(field(s, "publicKey"))?;
            item.ssh_fingerprint = text(field(s, "keyFingerprint"))?;
        }
        ItemKind::Note => {}
    }
    Ok(Some(item))
}

/// The folders (under the user key) and the organisations' collections
/// (under their org key) of a sync reply; one that does not decrypt is left out.
pub fn groups(sync: &Value, k: &Keys) -> Vec<crate::vault::library::GroupRaw> {
    use crate::vault::library::GroupRaw;
    let mut out = Vec::new();
    for f in field(sync, "folders").as_array().into_iter().flatten() {
        if let (Some(id), Some(name)) = (str_field(f, "id"), str_field(f, "name"))
            && let Ok(name) = decrypt_text(&name, k.user)
        {
            out.push(GroupRaw {
                id,
                name,
                collection: false,
            });
        }
    }
    for c in field(sync, "collections").as_array().into_iter().flatten() {
        let key = str_field(c, "organizationId")
            .and_then(|org| k.orgs.iter().find(|(id, _)| *id == org).map(|x| &x.1));
        if let (Some(id), Some(name), Some(key)) = (str_field(c, "id"), str_field(c, "name"), key)
            && let Ok(name) = decrypt_text(&name, key)
        {
            out.push(GroupRaw {
                id,
                name,
                collection: true,
            });
        }
    }
    out
}

/// The items of a sync reply, and how many did not decrypt.
pub fn items(sync: &Value, k: &Keys) -> (Vec<Item>, usize) {
    let mut out = Vec::new();
    let mut bad = 0;
    for c in field(sync, "ciphers").as_array().into_iter().flatten() {
        match one(c, k) {
            Ok(Some(i)) => out.push(i),
            Ok(None) => {}
            Err(_) => bad += 1,
        }
    }
    (out, bad)
}
