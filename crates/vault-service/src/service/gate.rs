//! The SSH confirm gate (105): `[vault.ssh] ask = "sheet"` (default, SS1)
//! asks in the vault's own sheets app (`Sheet::Ssh`), "Allow for this
//! session" allows the key until the vault locks; `"shell"` (VS1) asks
//! every connected shell (`ssh_ask`), the first answer counts, "remember"
//! allows the key for 10 minutes. 30 s, no sheets app or no shell: denied.
//! `[vault.ssh] confirm` = "never" allows at once, "session" remembers an
//! allowed key until the vault locks.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use spectra_vault_core::config::{Confirm, SshAsk};
use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::Sheet;

use super::core::Core;
use crate::ssh::agent::{Answer, Ask, Gate};

pub const WAIT: Duration = Duration::from_secs(30);
pub const REMEMBER: Duration = Duration::from_secs(10 * 60);

pub struct ShellGate(pub Arc<Core>);

impl Gate for ShellGate {
    fn ask(&self, a: Ask) -> Answer {
        let core = self.0.clone();
        Box::pin(async move { decide(&core, a, WAIT).await })
    }
}

pub async fn decide(core: &Core, a: Ask, wait: Duration) -> bool {
    let ssh = core.cfg().ssh;
    if ssh.confirm == Confirm::Never {
        return true;
    }
    if let Some(until) = core.ssh_allowed.lock().unwrap().get(&a.key_id)
        && until.is_none_or(|t| Instant::now() < t)
    {
        return true;
    }
    let key_id = a.key_id.clone();
    let (allow, until) = match ssh.ask {
        SshAsk::Sheet => {
            let (allow, session) = in_sheet(core, a, wait).await;
            // Allow for this session: until the vault locks.
            (
                allow,
                (session || ssh.confirm == Confirm::Session).then_some(None),
            )
        }
        SshAsk::Shell => {
            let (allow, remember) = in_shell(core, a, wait).await;
            let until = match (ssh.confirm, remember) {
                (Confirm::Session, _) => Some(None),
                (_, true) => Some(Some(Instant::now() + REMEMBER)),
                _ => None,
            };
            (allow, until)
        }
    };
    if allow && let Some(u) = until {
        core.ssh_allowed.lock().unwrap().insert(key_id, u);
    }
    allow
}

/// SS1: (allow, for this session).
async fn in_sheet(core: &Core, a: Ask, wait: Duration) -> (bool, bool) {
    let sheet = Sheet::Ssh {
        key: a.key,
        account: a.account,
        fingerprint: a.fingerprint,
        program: a.program,
        host_key: a.host_key,
        timeout_s: wait.as_secs().max(1) as u32,
    };
    match core.ask_once(sheet, wait).await {
        Some(ans) => (ans.ok, ans.ok && ans.remember),
        None => {
            eprintln!("vault: ssh: no answer from the sheets app; denied");
            (false, false)
        }
    }
}

/// VS1: (allow, remember).
async fn in_shell(core: &Core, a: Ask, wait: Duration) -> (bool, bool) {
    if core.events.receiver_count() == 0 {
        eprintln!("vault: ssh: no shell to ask; denied");
        return (false, false);
    }
    let id = core.next_ask.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = spectra_rt::sync::oneshot::channel();
    core.asks.lock().unwrap().insert(id, tx);
    let _ = core.events.send(ServerMsg::SshAsk {
        id,
        key: a.key,
        account: a.account,
        fingerprint: a.fingerprint,
        program: a.program,
        host_key: a.host_key,
    });
    let r = spectra_rt::time::timeout(wait, rx).await;
    if core.asks.lock().unwrap().remove(&id).is_some() {
        let _ = core.events.send(ServerMsg::SshGone { id });
    }
    match r {
        Ok(Ok(answer)) => answer,
        _ => (false, false),
    }
}

#[cfg(test)]
#[path = "gate_tests.rs"]
mod tests;
