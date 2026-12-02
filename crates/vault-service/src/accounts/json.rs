//! The files (106): `<dir>/accounts.json` (the kit's store), and per
//! account `<dir>/<name>/keys.json` and `<dir>/<name>/sync.json`, 0600 in
//! 0700 dirs. A 105 accounts.json (a list of records) is moved over first
//! (`super::migrate`).

use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::Context;
use spectra_accounts::Store as Roster;
use spectra_accounts::store as kit;

use super::{AccountStore, migrate, valid_name};
use crate::vault::provider::AccountRecord;

pub struct JsonStore {
    dir: PathBuf,
}

pub const KEYS: &str = "keys.json";
/// The app rules (114).
pub const SCOPES: &str = "scopes.json";

pub(super) fn write_private(path: &Path, text: &str) -> anyhow::Result<()> {
    let dir = path.parent().context("no parent")?;
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .with_context(|| format!("writing {}", tmp.display()))?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn read_opt(p: &Path) -> anyhow::Result<Option<String>> {
    match std::fs::read_to_string(p) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", p.display())),
    }
}

impl JsonStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn account_dir(&self, name: &str) -> anyhow::Result<PathBuf> {
        anyhow::ensure!(valid_name(name), "bad account name {name:?}");
        Ok(self.dir.join(name))
    }

    fn migrated(&self) -> anyhow::Result<()> {
        migrate::migrate(&self.dir).map(|_| ())
    }
}

impl AccountStore for JsonStore {
    fn roster(&self) -> anyhow::Result<Roster> {
        self.migrated()?;
        kit::read(&self.dir.join(kit::FILE)).map_err(|e| anyhow::anyhow!("accounts.json: {e}"))
    }

    fn set_roster(&self, s: &Roster) -> anyhow::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700))?;
        kit::save(&self.dir.join(kit::FILE), s).context("writing accounts.json")
    }

    fn load(&self) -> anyhow::Result<Vec<AccountRecord>> {
        self.migrated()?;
        let rd = match std::fs::read_dir(&self.dir) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !valid_name(&name) || !e.path().is_dir() {
                continue;
            }
            let p = e.path().join(KEYS);
            let Some(t) = read_opt(&p)? else { continue };
            match serde_json::from_str::<AccountRecord>(&t) {
                Ok(r) if r.name == name => out.push(r),
                Ok(_) => eprintln!("vault: {}: another account's name; ignored", p.display()),
                Err(e) => eprintln!("vault: {}: {e}; ignored", p.display()),
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    fn save(&self, recs: &[AccountRecord]) -> anyhow::Result<()> {
        for r in recs {
            let p = self.account_dir(&r.name)?.join(KEYS);
            write_private(&p, &serde_json::to_string_pretty(r)?)?;
        }
        Ok(())
    }

    fn cache(&self, name: &str) -> anyhow::Result<Option<String>> {
        read_opt(&self.account_dir(name)?.join("sync.json"))
    }

    fn set_cache(&self, name: &str, text: &str) -> anyhow::Result<()> {
        write_private(&self.account_dir(name)?.join("sync.json"), text)
    }

    fn scopes(&self) -> anyhow::Result<Option<String>> {
        read_opt(&self.dir.join(SCOPES))
    }

    fn set_scopes(&self, text: &str) -> anyhow::Result<()> {
        write_private(&self.dir.join(SCOPES), text)
    }

    fn remove(&self, name: &str) -> anyhow::Result<()> {
        let d = self.account_dir(name)?;
        for f in [KEYS, "sync.json"] {
            let _ = std::fs::remove_file(d.join(f));
        }
        let _ = std::fs::remove_dir(&d);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spectra_accounts::store::Stored;

    #[test]
    fn round_trip_private_files() {
        let t = tempfile::tempdir().unwrap();
        let s = JsonStore::new(t.path().join("vault"));
        assert!(s.load().unwrap().is_empty());
        assert!(s.roster().unwrap().added.is_empty());
        let r = AccountRecord {
            name: "personal".into(),
            server: "http://127.0.0.1:1".into(),
            user_key: "2.wrapped".into(),
            ..Default::default()
        };
        s.save(std::slice::from_ref(&r)).unwrap();
        assert_eq!(s.load().unwrap(), [r]);
        let mut ro = Roster::default();
        ro.add(Stored {
            name: "personal".into(),
            kind: "bitwarden".into(),
            ..Default::default()
        })
        .unwrap();
        s.set_roster(&ro).unwrap();
        assert_eq!(s.roster().unwrap(), ro);
        s.set_cache("personal", "{}").unwrap();
        assert_eq!(s.cache("personal").unwrap().as_deref(), Some("{}"));
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&t.path().join("vault/accounts.json")), 0o600);
        assert_eq!(mode(&t.path().join("vault/personal/keys.json")), 0o600);
        assert_eq!(mode(&t.path().join("vault/personal/sync.json")), 0o600);
        assert_eq!(mode(&t.path().join("vault/personal")), 0o700);
        assert_eq!(s.scopes().unwrap(), None);
        s.set_scopes("{}").unwrap();
        assert_eq!(s.scopes().unwrap().as_deref(), Some("{}"));
        assert_eq!(mode(&t.path().join("vault/scopes.json")), 0o600);
        assert_eq!(s.load().unwrap().len(), 1, "not an account");
        // The fields file never holds a key.
        let text = std::fs::read_to_string(t.path().join("vault/accounts.json")).unwrap();
        assert!(!text.contains("wrapped"), "{text}");
        s.remove("personal").unwrap();
        assert_eq!(s.cache("personal").unwrap(), None);
        assert!(s.load().unwrap().is_empty());
        assert!(s.set_cache("../x", "").is_err());
        assert!(!valid_name("a b") && !valid_name(".x") && valid_name("work-2"));
    }
}
