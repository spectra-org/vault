//! The one-time move onto the accounts kit (106). Phase 1 (105) kept one
//! `accounts.json` holding a list of records (fields and keys together).
//! Now the kit's `accounts.json` holds the fields (name, kind, url, email)
//! and each account's keys go to `<name>/keys.json`. The old file is kept
//! as `accounts.json.pre106` (never overwritten); keys are written before
//! the new accounts.json replaces the old one, so a stop half-way runs
//! again next time and ends the same. A file in the kit's shape: nothing
//! to do.

use std::path::Path;

use anyhow::Context;
use serde_json::Value;
use spectra_accounts::store::{self as kit, Stored};
use spectra_accounts::{Fields, Store as Roster};
use spectra_vault_core::config::accounts::KIND;

use super::json::{KEYS, write_private};
use super::valid_name;
use crate::vault::provider::AccountRecord;

pub const BACKUP: &str = "accounts.json.pre106";

/// Moves a 105 accounts.json over; true when it did.
pub fn migrate(dir: &Path) -> anyhow::Result<bool> {
    let p = dir.join(kit::FILE);
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e).with_context(|| format!("reading {}", p.display())),
    };
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&text) else {
        return Ok(false);
    };
    let recs: Vec<AccountRecord> = serde_json::from_value(Value::Array(list))
        .with_context(|| format!("reading {} (105)", p.display()))?;
    let bak = dir.join(BACKUP);
    if !bak.exists() {
        write_private(&bak, &text)?;
    }
    let mut roster = Roster::default();
    for r in &recs {
        if !valid_name(&r.name) {
            eprintln!(
                "vault: account {:?}: not a usable name; left in {BACKUP}",
                r.name
            );
            continue;
        }
        write_private(
            &dir.join(&r.name).join(KEYS),
            &serde_json::to_string_pretty(r)?,
        )?;
        let mut fields = Fields::new();
        fields.insert("url".into(), r.server.clone().into());
        fields.insert("email".into(), r.email.clone().into());
        let _ = roster.add(Stored {
            name: r.name.clone(),
            kind: KIND.into(),
            adopted: false,
            fields,
        });
    }
    kit::save(&p, &roster).context("writing accounts.json")?;
    eprintln!(
        "vault: {} account(s) moved to the accounts kit (106); the old file is {BACKUP}",
        roster.added.len()
    );
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{AccountStore, JsonStore};
    use crate::vault::provider::Kdf;

    fn old(name: &str) -> AccountRecord {
        AccountRecord {
            name: name.into(),
            server: "https://pw.example.org".into(),
            email: format!("{name}@example.org"),
            kdf: Kdf {
                kind: 0,
                iterations: 600000,
                ..Default::default()
            },
            device_id: "dev".into(),
            user_key: "2.userkey".into(),
            private_key: Some("2.private".into()),
            refresh: Some("2.refresh".into()),
            pin: Some("2.pin".into()),
            synced: 42,
        }
    }

    #[test]
    fn a_105_file_moves_once_with_a_backup() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("vault");
        std::fs::create_dir_all(&d).unwrap();
        let recs = [old("personal"), old("work")];
        let text = serde_json::to_string_pretty(&recs).unwrap();
        std::fs::write(d.join("accounts.json"), &text).unwrap();

        let s = JsonStore::new(d.clone());
        // Reading moves it.
        let mut loaded = s.load().unwrap();
        loaded.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(loaded, recs);
        assert_eq!(std::fs::read_to_string(d.join(BACKUP)).unwrap(), text);
        let ro = s.roster().unwrap();
        let names: Vec<_> = ro.added.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["personal", "work"]);
        let p = ro.find("personal").unwrap();
        assert_eq!(p.kind, "bitwarden");
        assert_eq!(p.fields["url"], "https://pw.example.org");
        assert_eq!(p.fields["email"], "personal@example.org");
        let fields = std::fs::read_to_string(d.join("accounts.json")).unwrap();
        for secret in ["userkey", "private", "refresh", "2.pin", "dev"] {
            assert!(!fields.contains(secret), "{fields}");
        }

        // Idempotent: nothing more happens, the backup stays the 105 file.
        assert!(!migrate(&d).unwrap());
        std::fs::write(d.join(BACKUP), "changed").unwrap();
        assert!(!migrate(&d).unwrap());
        assert_eq!(std::fs::read_to_string(d.join(BACKUP)).unwrap(), "changed");
        assert_eq!(s.load().unwrap().len(), 2);
    }

    #[test]
    fn a_stop_half_way_runs_again() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().to_path_buf();
        let text = serde_json::to_string(&[old("personal")]).unwrap();
        std::fs::write(d.join("accounts.json"), &text).unwrap();
        // The backup and keys were written, accounts.json not yet.
        std::fs::write(d.join(BACKUP), &text).unwrap();
        assert!(migrate(&d).unwrap());
        assert_eq!(JsonStore::new(d.clone()).load().unwrap(), [old("personal")]);
        assert!(!migrate(&d).unwrap());
    }

    #[test]
    fn nothing_and_the_kit_shape_are_left_alone() {
        let t = tempfile::tempdir().unwrap();
        assert!(!migrate(t.path()).unwrap());
        std::fs::write(
            t.path().join("accounts.json"),
            r#"{"version":1,"added":[]}"#,
        )
        .unwrap();
        assert!(!migrate(t.path()).unwrap());
        assert!(!t.path().join(BACKUP).exists());
    }
}
