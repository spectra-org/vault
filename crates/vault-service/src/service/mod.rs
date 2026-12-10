//! The vault service (105): `spectra-vault serve`. One per socket; it owns
//! every account's keys (`core`), answers clients (`clients`), runs the SSH
//! agent while `[vault.ssh] enable` (`gate` asks the shell), locks on idle,
//! the screen lock and suspend. Config: vault.toml or Spectra's `[vault]`,
//! watched (a valid change applies at once; open accounts stay open). Stops
//! on `quit` (locking everything), SIGTERM/SIGINT, or, while the vault is
//! off, once no client was connected for `IDLE` and nothing is open.

mod account_ops;
pub(crate) mod account_page;
pub mod clients;
pub mod core;
pub mod gate;
mod items;
mod keyring_unlock;
mod output;
mod scope;
mod secret_hashes;
pub mod sheets;
pub mod signin;
mod socket;
mod sync;
mod unlock_sheet;
pub mod write;

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use spectra_rt::sync::{mpsc, watch as wch};
use spectra_rt::time::Instant;
use spectra_vault_core::config::{self, Config, Source};
use spectra_vault_core::protocol::{self, ServerMsg};

use crate::accounts::AccountStore;
use crate::ssh;
use crate::vault::Vault;
pub use core::{Core, Deps};
pub use socket::claim;

const IDLE: Duration = Duration::from_secs(10);
const TICK: Duration = Duration::from_secs(1);

pub struct Opts {
    pub socket: PathBuf,
    /// Where the SSH agent listens while it is on.
    pub ssh_socket: Option<PathBuf>,
    pub store: Arc<dyn AccountStore>,
    pub deps: Deps,
    pub source: Box<dyn Fn() -> Source + Send>,
    pub shutdown: Pin<Box<dyn Future<Output = ()>>>,
    /// The real session: watch logind for suspend and the accessibility bus
    /// (autofill), start the signed-in target (systemd); off in tests (no
    /// system bus, never the real session bus or user manager).
    pub session: bool,
}

fn load(src: &Source) -> Option<Config> {
    match config::load(src) {
        // 106 fix: the service is the installed app; a config that does not
        // set `enable` means on.
        Ok(mut c) => {
            for w in c.warnings() {
                eprintln!("{w}");
            }
            if !c.enable_set {
                c.enable = true;
            }
            Some(c)
        }
        Err(e) => {
            eprintln!("vault: config: {e:#}");
            None
        }
    }
}

fn start_agent(core: &Arc<Core>, path: &Option<PathBuf>) -> Option<spectra_rt::JoinHandle<()>> {
    let path = path.as_ref()?;
    match ssh::bind(path) {
        Ok(l) => {
            eprintln!("vault: ssh agent on {}", path.display());
            Some(spectra_rt::spawn(ssh::run(
                l,
                Arc::new(ssh::VaultKeys(core.vault.clone())),
                Arc::new(gate::ShellGate(core.clone())),
            )))
        }
        Err(e) => {
            eprintln!("vault: ssh agent: {e}");
            None
        }
    }
}

pub async fn serve(mut o: Opts) -> anyhow::Result<()> {
    // No core dumps and no ptrace by other processes of this user (Yama).
    let _ = rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable);
    let Some(mut bound) = socket::claim(&o.socket).await? else {
        eprintln!("vault: one is already running ({})", o.socket.display());
        return Ok(());
    };
    eprintln!(
        "vault: service {} on {}",
        std::process::id(),
        o.socket.display()
    );
    let mut src = (o.source)();
    let mut cfg = load(&src).unwrap_or_default();
    let vault = Vault::load(o.store.clone())?;
    let core = Core::new(vault, cfg.clone(), o.deps);
    core.accounts.set_source(&src);
    core.publish();
    if o.session {
        core.signed_in.set(Arc::new(crate::session::Systemd));
    }
    if o.session
        && let Some(d) = spectra_vault_core::paths::state_dir(&spectra_vault_core::paths::env)
    {
        core.browsers.never.load(d.join("browser-never.json"));
    }
    let (bye_tx, bye_rx) = wch::channel(false);
    let (quit_tx, mut quit_rx) = mpsc::unbounded_channel();
    let ctx = Arc::new(clients::Ctx {
        core: core.clone(),
        bye: bye_rx,
        quit: quit_tx,
        hello: protocol::line(&ServerMsg::Hello {
            version: protocol::VERSION,
            pid: std::process::id(),
            build: spectra_vault_core::launch::Build::running().id,
        }),
        clients: Default::default(),
    });
    let server = spectra_rt::spawn(clients::serve(bound.listener.clone(), ctx.clone()));
    let mut agent = if cfg.ssh.enable {
        start_agent(&core, &o.ssh_socket)
    } else {
        None
    };
    let mut passkeys = crate::fido::start(&core, &cfg);
    let mut autofill = if o.session {
        crate::autofill::start(&core)
    } else {
        None
    };
    let keyring_unlock = spectra_rt::spawn(keyring_unlock::at_start(core.clone()));
    let (sleep_tx, mut sleep_rx) = mpsc::unbounded_channel();
    let sleeper = o.session.then(|| {
        spectra_rt::spawn(async move {
            if let Err(e) = crate::lock::sleep(sleep_tx).await {
                eprintln!("vault: no suspend watch ({e})");
            }
        })
    });
    let mut watch = spectra_servicekit::watch::Watch::new(src.clone(), None);
    let mut alone_since: Option<Instant> = None;
    loop {
        spectra_rt::select! {
            _ = quit_rx.recv() => {
                eprintln!("vault: quit");
                core.lock(None, "quit");
                bound.release();
                bye_tx.send_replace(true);
                break;
            },
            Some(s) = sleep_rx.recv() => {
                let c = core.cfg();
                if c.lock.on_suspend {
                    core.lock(None, "suspend");
                }
                if crate::fingerprint::held::forget_before_sleep(c.unlock.fingerprint.forget_on_suspend, s.may_hibernate) {
                    core.finger_forget(None, crate::fingerprint::Why::Sleep);
                }
                let _ = s.done.send(());
            },
            () = spectra_rt::time::sleep(TICK) => {
                if let Some(new) = watch.tick((o.source)())
                    && let Some(c) = load(&new)
                {
                    src = new;
                    core.accounts.set_source(&src);
                    let ssh_changed = c.ssh.enable != cfg.ssh.enable;
                    let autofill_changed = c.enable != cfg.enable || c.autofill != cfg.autofill;
                    let passkeys_changed = c.passkeys.enable != cfg.passkeys.enable
                        || c.passkeys.socket != cfg.passkeys.socket;
                    let finger_off = cfg.unlock.fingerprint.enable && !c.unlock.fingerprint.enable;
                    cfg = c;
                    *core.cfg.lock().unwrap() = cfg.clone();
                    if finger_off {
                        core.finger_forget(None, crate::fingerprint::Why::Forgotten);
                    }
                    if passkeys_changed {
                        if let Some(p) = passkeys.take() {
                            p.abort();
                        }
                        passkeys = crate::fido::start(&core, &cfg);
                    }
                    if autofill_changed && o.session {
                        if let Some(a) = autofill.take() {
                            a.abort();
                        }
                        core.autofill_hide();
                        autofill = crate::autofill::start(&core);
                    }
                    if ssh_changed {
                        if let Some(a) = agent.take() {
                            a.abort();
                            if let Some(p) = &o.ssh_socket {
                                let _ = std::fs::remove_file(p);
                            }
                        }
                        if cfg.ssh.enable {
                            agent = start_agent(&core, &o.ssh_socket);
                        }
                    }
                    core.publish();
                    eprintln!("vault: config reloaded ({})", src.path().map_or("defaults".into(), |p| p.display().to_string()));
                }
                core.tick().await;
                let open = core.vault.lock().unwrap().any_open();
                let alone = ctx.clients.load(Ordering::Relaxed) == 0 && !cfg.enable && !open;
                match (alone, alone_since) {
                    (false, _) => alone_since = None,
                    (true, None) => alone_since = Some(Instant::now()),
                    (true, Some(t)) if t.elapsed() >= IDLE => {
                        eprintln!("vault: off and no client; stopping");
                        break;
                    }
                    _ => {}
                }
            },
            () = &mut o.shutdown => {
                eprintln!("vault: stopping");
                core.lock(None, "stopping");
                bound.release();
                break;
            },
        }
    }
    keyring_unlock.abort();
    if let Some(a) = autofill {
        a.abort();
    }
    if let Some(p) = passkeys {
        p.abort();
    }
    if let Some(a) = agent {
        a.abort();
        if let Some(p) = &o.ssh_socket {
            let _ = std::fs::remove_file(p);
        }
    }
    if let Some(s) = sleeper {
        s.abort();
    }
    spectra_rt::time::sleep(Duration::from_millis(100)).await;
    server.abort();
    drop(bound);
    Ok(())
}

#[cfg(test)]
mod account_live_tests;
#[cfg(test)]
mod account_tests;
#[cfg(test)]
mod app_tests;
#[cfg(test)]
mod daemon_client_tests;
#[cfg(test)]
mod keyring_tests;
#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod sheet_tests;
#[cfg(test)]
mod tests;
