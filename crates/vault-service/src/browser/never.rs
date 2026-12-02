//! Sites the user said "Never for this site" to: no save offer there. Vault
//! app state (`<state>/vault/browser-never.json`, a list of hosts), never
//! config. Without a file (tests) the list lives in memory only.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Default)]
pub struct Never {
    file: Mutex<Option<PathBuf>>,
    hosts: Mutex<BTreeSet<String>>,
}

impl Never {
    /// Reads the list from `path` and keeps it there from now on.
    pub fn load(&self, path: PathBuf) {
        let list: Vec<String> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        *self.hosts.lock().unwrap() = list.into_iter().collect();
        *self.file.lock().unwrap() = Some(path);
    }

    pub fn has(&self, host: &str) -> bool {
        self.hosts.lock().unwrap().contains(host)
    }

    pub fn add(&self, host: &str) {
        let list = {
            let mut h = self.hosts.lock().unwrap();
            h.insert(host.to_string());
            h.iter().cloned().collect::<Vec<_>>()
        };
        if let Some(p) = self.file.lock().unwrap().as_ref() {
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let text = serde_json::to_string_pretty(&list).unwrap_or_default();
            if let Err(e) = std::fs::write(p, text) {
                eprintln!("vault: browser: never-save list not written ({e})");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_in_its_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("vault/browser-never.json");
        let n = Never::default();
        n.load(p.clone());
        assert!(!n.has("x.org"));
        n.add("x.org");
        let again = Never::default();
        again.load(p);
        assert!(again.has("x.org") && !again.has("y.org"));
    }
}
