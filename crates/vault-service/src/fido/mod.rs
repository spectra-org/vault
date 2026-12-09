//! Passkeys as a virtual FIDO2 key (105 phase 3, `[vault.passkeys]`): the
//! service connects to spectra-fido-helper (`link`), which gives this user
//! one uhid security key; browsers and libfido2 talk CTAP2 to it. Reports
//! go through `spectra_vault_fido::hid::Transport`; makeCredential
//! (`make`) and getAssertion (`assert`) ask the user in the vault's sheets
//! (`ask`) and use the vault's Bitwarden passkeys (`save` writes new ones).
//! Logs name only the RP id and the outcome.

mod ask;
mod assert;
mod debug;
pub mod link;
mod make;
mod pin;
pub mod save;
mod stored;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use spectra_rt::sync::{mpsc, watch};
use spectra_rt::time::{Instant, sleep_until};
use spectra_vault_fido::ctap2::response;
use spectra_vault_fido::hid::{Cmd, KeepaliveStatus, Out, Transport};
use spectra_vault_fido::{Authenticator, Request};

use crate::service::Core;
use ask::Ask;
use link::Link;

/// Between tries to reach an absent helper.
pub const RETRY: Duration = Duration::from_secs(5);
/// Transport ticks and keepalives while a request waits on the user.
const TICK: Duration = Duration::from_millis(100);

/// Starts `run` when `[passkeys] enable`; abort the handle to stop.
pub fn start(
    core: &Arc<Core>,
    cfg: &spectra_vault_core::config::Config,
) -> Option<spectra_rt::JoinHandle<()>> {
    cfg.passkeys
        .enable
        .then(|| spectra_rt::spawn(run(core.clone(), PathBuf::from(&cfg.passkeys.socket))))
}

/// Runs while passkeys are on (abort the task to stop): keeps the virtual
/// key connected, retrying every `RETRY`; says once that the helper is
/// missing, not on every try.
pub async fn run(core: Arc<Core>, socket: PathBuf) {
    let mut told = false;
    loop {
        match Link::connect(&socket) {
            Ok(link) => {
                eprintln!("vault: passkeys: virtual key ready");
                told = false;
                serve(core.clone(), link).await;
                eprintln!("vault: passkeys: the helper hung up");
            }
            Err(e) if !told => {
                eprintln!(
                    "vault: passkeys: no helper at {} ({e}); retrying every {} s",
                    socket.display(),
                    RETRY.as_secs()
                );
                told = true;
            }
            Err(_) => {}
        }
        spectra_rt::time::sleep(RETRY).await;
    }
}

/// The request being answered.
struct Job {
    cid: u32,
    cancel: watch::Sender<bool>,
}

/// One connection: until the helper hangs up.
pub async fn serve(core: Arc<Core>, mut link: Link) {
    let mut t = Transport::new();
    let (done_tx, mut done_rx) = mpsc::unbounded_channel::<(u32, Vec<u8>)>();
    let mut job: Option<Job> = None;
    let pin_session: pin::PinRef = Arc::default();
    let mut next = Instant::now() + TICK;
    loop {
        let outs = spectra_rt::select! {
            r = link.rx.recv() => match r {
                Some(r) => t.report(&r, std::time::Instant::now()),
                None => break,
            },
            Some((cid, reply)) = done_rx.recv() => {
                if job.as_ref().is_some_and(|j| j.cid == cid) {
                    job = None;
                }
                t.respond(cid, Cmd::Cbor, &reply).into_iter().map(Out::Send).collect()
            },
            () = sleep_until(next) => {
                next = Instant::now() + TICK;
                let mut outs = t.tick(std::time::Instant::now());
                if let Some(j) = &job
                    && t.pending() == Some(j.cid)
                    && !t.cancelled(j.cid)
                {
                    outs.push(Out::Send(t.keepalive(j.cid, KeepaliveStatus::UpNeeded)));
                }
                outs
            },
        };
        for o in outs {
            match o {
                Out::Send(r) => {
                    if link.send(&r).is_err() {
                        break;
                    }
                }
                Out::Cancel { cid } => {
                    if let Some(j) = job.as_ref().filter(|j| j.cid == cid) {
                        j.cancel.send_replace(true);
                    }
                }
                Out::Request { cid, payload, .. } => {
                    let reply = |p: &[u8], t: &mut Transport| {
                        for r in t.respond(cid, Cmd::Cbor, p) {
                            let _ = link.send(&r);
                        }
                    };
                    let req = match Request::parse(&payload) {
                        Ok(r) => r,
                        Err(e) => {
                            if debug::on(core.cfg().passkeys.debug) {
                                // E.g. 0x0a credential management (fido2-token -L).
                                eprintln!(
                                    "vault: passkeys debug: command 0x{:02x} refused ({e})",
                                    payload.first().copied().unwrap_or(0)
                                );
                            }
                            reply(&e.reply(), &mut t);
                            continue;
                        }
                    };
                    if let Some(r) = Authenticator::immediate(&req) {
                        if debug::on(core.cfg().passkeys.debug) {
                            // Only getInfo, reset, getNextAssertion get here.
                            debug::status(true, &format!("{req:?}"), &r);
                        }
                        reply(&r, &mut t);
                        continue;
                    }
                    let (cancel, rx) = watch::channel(false);
                    let mut ask = Ask::new(core.clone(), rx);
                    let done = done_tx.clone();
                    let pin = pin_session.clone();
                    let dbg = debug::on(core.cfg().passkeys.debug);
                    let task = async move {
                        let r = match req {
                            Request::MakeCredential(m) => make::run(&mut ask, m, &pin).await,
                            Request::GetAssertion(g) => assert::run(&mut ask, g, &pin).await,
                            Request::ClientPin(c) => {
                                let what = format!("{c:?}");
                                let r = pin::client_pin(&mut ask, &pin, c).await;
                                debug::status(dbg, &what, &r);
                                r
                            }
                            Request::CredentialManagement(c) => {
                                let what = format!("credMgmt sub {}", c.sub_command);
                                let r = pin::cred_mgmt(&ask, &pin, c);
                                debug::status(dbg, &what, &r);
                                r
                            }
                            // Selection: we are the key the user means.
                            _ => response::empty_ok(),
                        };
                        drop(ask);
                        let _ = done.send((cid, r));
                    };
                    spectra_rt::spawn(task);
                    job = Some(Job { cid, cancel });
                }
            }
        }
    }
    if let Some(j) = job {
        j.cancel.send_replace(true);
    }
}

#[cfg(test)]
mod finger_tests;
#[cfg(test)]
mod test_host;
#[cfg(test)]
mod tests;
