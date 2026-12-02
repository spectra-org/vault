//! The fake provider's item writes: the server's items are
//! a plain JSON array; saves, deletes, restores and purges change it like
//! Bitwarden would (a changed password goes into `history`).

use anyhow::{anyhow, bail};
use serde_json::{Value, json};

use crate::vault::write::{ItemChange, ItemWrite};

fn find<'a>(items: &'a mut [Value], id: &str) -> anyhow::Result<&'a mut Value> {
    items
        .iter_mut()
        .find(|i| i["id"] == id)
        .ok_or_else(|| anyhow!("no such item (404)"))
}

fn apply(i: &mut Value, c: &ItemChange) {
    let mut set = |k: &str, v: Value| {
        i[k] = v;
    };
    if let Some(n) = &c.name {
        set("name", json!(n));
    }
    if let Some(u) = &c.username {
        set("username", json!(u));
    }
    if let Some(t) = &c.totp {
        set("totp", json!(t.expose()));
    }
    if let Some(n) = &c.notes {
        set("notes", json!(n.expose()));
    }
    if let Some(l) = &c.links {
        set(
            "uris",
            Value::Array(l.iter().map(|(u, _)| json!(u)).collect()),
        );
    }
    if let Some(f) = &c.folder {
        set("folder", json!(f));
    }
    if let Some(f) = c.favorite {
        set("favorite", json!(f));
    }
    if let Some(p) = &c.password {
        let old = i["password"].as_str().unwrap_or_default().to_string();
        if old != p.expose() {
            if !old.is_empty() {
                let mut h = i["history"].as_array().cloned().unwrap_or_default();
                h.insert(
                    0,
                    json!({"date": "2026-11-24T10:00:00.000Z", "password": old}),
                );
                i["history"] = Value::Array(h);
            }
            i["password"] = json!(p.expose());
        }
    }
}

/// Applies `w` to the items JSON; returns it and the item's id.
pub fn write(items: &str, w: &ItemWrite) -> anyhow::Result<(String, String)> {
    let mut v: Vec<Value> = serde_json::from_str(items)?;
    let id = match w {
        ItemWrite::Save(c) => match &c.id {
            Some(id) => {
                apply(find(&mut v, id)?, c);
                id.clone()
            }
            None => {
                let id = format!("new{}", v.len() + 1);
                let mut i = json!({"id": id, "kind": c.kind});
                apply(&mut i, c);
                v.push(i);
                id
            }
        },
        ItemWrite::Delete(id) => {
            find(&mut v, id)?["deleted"] = json!("2026-11-24T10:00:00.000Z");
            id.clone()
        }
        ItemWrite::Restore(id) => {
            find(&mut v, id)?["deleted"] = json!("");
            id.clone()
        }
        ItemWrite::Purge(id) => {
            let before = v.len();
            v.retain(|i| i["id"] != id.as_str());
            if v.len() == before {
                bail!("no such item (404)");
            }
            id.clone()
        }
    };
    Ok((serde_json::to_string(&v)?, id))
}
