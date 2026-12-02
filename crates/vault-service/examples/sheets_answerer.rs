//! Test only (105 passkeys VM check): a scripted sheets app. Connects to
//! the vault service as client "sheets" and answers every sheet at once:
//! passkey_save → the first target, else `new:<first account>`; passkey →
//! the first choice (none: cancel); unlock → `$SHEETS_PASSWORD`; anything
//! else → cancel. Prints one line per sheet (kind, rp, the choice).
//! `sheets_answerer [<socket>]` (default: the service's socket by the env).

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

use serde_json::{Value, json};

fn answer(s: &Value) -> Value {
    let id = s["id"].clone();
    let first = |k: &str| s[k][0]["id"].as_str().map(str::to_string);
    match s["kind"].as_str().unwrap_or("") {
        "passkey_save" => {
            let choice = first("targets")
                .unwrap_or_else(|| format!("new:{}", s["accounts"][0].as_str().unwrap_or("")));
            json!({"type": "sheet_answer", "id": id, "ok": true, "choice": choice})
        }
        "passkey" => match first("choices") {
            Some(c) => json!({"type": "sheet_answer", "id": id, "ok": true, "choice": c}),
            None => json!({"type": "sheet_answer", "id": id, "ok": false}),
        },
        "unlock" => json!({"type": "sheet_answer", "id": id, "ok": true,
            "secret": std::env::var("SHEETS_PASSWORD").unwrap_or_default()}),
        _ => json!({"type": "sheet_answer", "id": id, "ok": false}),
    }
}

fn main() -> anyhow::Result<()> {
    let sock = match std::env::args().nth(1) {
        Some(p) => p.into(),
        None => spectra_vault_core::paths::socket(&spectra_vault_core::paths::env)
            .ok_or_else(|| anyhow::anyhow!("no socket (XDG_RUNTIME_DIR)"))?,
    };
    let mut w = UnixStream::connect(&sock)?;
    w.write_all(b"{\"type\":\"hello\",\"client\":\"sheets\"}\n")?;
    println!("sheets: connected");
    for line in BufReader::new(w.try_clone()?).lines() {
        let v: Value = serde_json::from_str(&line?).unwrap_or(Value::Null);
        if v["type"] != "sheet" {
            continue;
        }
        let a = answer(&v);
        println!(
            "sheets: {} {} -> {}",
            v["kind"].as_str().unwrap_or("?"),
            v["rp"].as_str().unwrap_or(""),
            a["choice"]
                .as_str()
                .unwrap_or(if a["ok"] == true { "ok" } else { "cancel" })
        );
        w.write_all(format!("{a}\n").as_bytes())?;
    }
    println!("sheets: the service went away");
    Ok(())
}
