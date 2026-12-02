//! Test only (105 passkeys VM check, 149 demo video): registers a throwaway
//! account on a local Vaultwarden and adds a login for example.org, or the
//! items of a JSON file instead:
//! `[{"type": "login", "name", "user", "pass", "totp"?, "uris"?: [..]},
//!   {"type": "note", "name", "text"}]`.
//! `vw_register <server> <email> <password> [items.json]`; never anything but
//! a test server (the testkit refuses nothing itself: the VM and the demo's
//! sandbox give it 127.0.0.1).

use anyhow::Context;
use serde_json::Value;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (server, email, password, items) = match a.as_slice() {
        [s, e, p] => (s, e, p, None),
        [s, e, p, i] => (s, e, p, Some(i)),
        _ => anyhow::bail!("usage: vw_register <server> <email> <password> [items.json]"),
    };
    use spectra_vault::bitwarden::testkit;
    testkit::register(server, email, password)?;
    let w = testkit::writer(server, email, password)?;
    let Some(items) = items else {
        let id = w.login(
            "Example",
            "alice@example.org",
            "hunter2",
            "",
            &["https://example.org/login"],
            true,
        )?;
        println!("registered {email}; login {id}");
        return Ok(());
    };
    let text = std::fs::read_to_string(items).with_context(|| format!("reading {items}"))?;
    let list: Vec<Value> = serde_json::from_str(&text).context("items: a JSON list")?;
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    for it in &list {
        match s(it, "type").as_str() {
            "note" => {
                w.note(&s(it, "name"), &s(it, "text"))?;
            }
            _ => {
                let uris: Vec<String> = it
                    .get("uris")
                    .and_then(Value::as_array)
                    .map(|u| {
                        u.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                let uris: Vec<&str> = uris.iter().map(String::as_str).collect();
                w.login(
                    &s(it, "name"),
                    &s(it, "user"),
                    &s(it, "pass"),
                    &s(it, "totp"),
                    &uris,
                    true,
                )?;
            }
        }
    }
    println!("registered {email}; {} items", list.len());
    Ok(())
}
