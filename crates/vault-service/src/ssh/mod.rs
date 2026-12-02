//! The SSH agent (105; `[vault.ssh] enable`, off by default): serves the
//! open vaults' SSH keys on `paths::ssh_socket` (0600 in a 0700 dir). Never
//! sets SSH_AUTH_SOCK for anyone: the user points it there.

pub mod agent;
pub mod keys;
pub mod wire;

use std::path::Path;
use std::sync::{Arc, Mutex};

use spectra_rt::net::{UnixListener, UnixStream};

use crate::vault::Vault;
use agent::{Gate, KeyInfo, KeySource};

/// The vault's keys, parsed when asked (nothing kept outside the vault).
pub struct VaultKeys(pub Arc<Mutex<Vault>>);

impl KeySource for VaultKeys {
    fn keys(&self) -> Vec<KeyInfo> {
        let v = self.0.lock().unwrap();
        v.ssh_keys()
            .into_iter()
            .filter_map(|(acc, item)| {
                let k = keys::Key::parse(item.ssh_private.as_ref()?)?;
                Some(KeyInfo {
                    id: format!("{acc}:{}", item.id),
                    name: item.name.clone(),
                    account: acc.to_string(),
                    blob: k.blob(),
                    fingerprint: k.fingerprint(),
                })
            })
            .collect()
    }

    fn sign(&self, id: &str, data: &[u8], flags: u32) -> Option<Vec<u8>> {
        let v = self.0.lock().unwrap();
        let (_, item) = v.item(id)?;
        keys::Key::parse(item.ssh_private.as_ref()?)?.sign(data, flags)
    }
}

/// The asking process's name (`/proc/<pid>/comm` of the socket peer).
fn peer_program(s: &UnixStream) -> String {
    use std::os::fd::AsFd;
    rustix::net::sockopt::socket_peercred(s.as_fd())
        .ok()
        .and_then(|c| {
            std::fs::read_to_string(format!("/proc/{}/comm", c.pid.as_raw_nonzero())).ok()
        })
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown program".into())
}

pub fn bind(path: &Path) -> std::io::Result<UnixListener> {
    use std::os::unix::fs::PermissionsExt;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
        std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700))?;
    }
    let _ = std::fs::remove_file(path);
    let l = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(l)
}

/// Accepts agent clients until aborted.
pub async fn run(listener: UnixListener, keys: Arc<dyn KeySource>, gate: Arc<dyn Gate>) {
    let mut conns = spectra_rt::JoinSet::new();
    loop {
        spectra_rt::select! {
            a = listener.accept() => if let Ok((s, _)) = a {
                let program = peer_program(&s);
                conns.spawn(agent::serve(s, program, keys.clone(), gate.clone()));
            },
            Some(_) = conns.join_next() => {},
        }
    }
}
