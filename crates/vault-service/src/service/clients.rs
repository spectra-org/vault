//! The service's clients (105): the shell and the CLI. Each gets `hello`
//! and the state, then every state change and the answers to its own
//! requests; a client that says it is the shell also gets the SSH
//! questions; the browser extension's host (client "browser", 115) gets
//! its fills only; the Spectra daemon (client "spectra") gets `hello` and `bye`
//! only. Requests run as their own tasks (an unlock does not hold up
//! a search). `quit` goes to the loop.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use spectra_rt::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, NextLine};
use spectra_rt::net::{UnixListener, UnixStream};
use spectra_rt::sync::{broadcast, mpsc, watch};
use spectra_vault_core::model::VaultInfo;
use spectra_vault_core::protocol::{ClientMsg, ServerMsg, line};

use super::core::Core;

/// A client that says nothing this long after connecting gets the state
/// anyway (the shell and the CLI say `hello` at once).
const GREET: Duration = Duration::from_millis(50);

pub struct Ctx {
    pub core: Arc<Core>,
    pub bye: watch::Receiver<bool>,
    pub quit: mpsc::UnboundedSender<()>,
    pub hello: String,
    pub clients: AtomicUsize,
}

pub async fn serve(listener: UnixListener, ctx: Arc<Ctx>) {
    let mut conns = spectra_rt::JoinSet::new();
    loop {
        spectra_rt::select! {
            a = listener.accept() => match a {
                Ok((s, _)) => { conns.spawn(client(s, ctx.clone())); },
                Err(_) => spectra_rt::time::sleep(Duration::from_millis(100)).await,
            },
            Some(_) = conns.join_next() => {},
        }
    }
}

fn state(i: &VaultInfo) -> String {
    line(&ServerMsg::State {
        vault: Box::new(i.clone()),
    })
}

async fn event(rx: &mut Option<broadcast::Receiver<ServerMsg>>) -> Option<ServerMsg> {
    match rx {
        Some(r) => r.recv().await.ok(),
        None => std::future::pending().await,
    }
}

async fn client(s: UnixStream, ctx: Arc<Ctx>) {
    if *ctx.bye.borrow() {
        return;
    }
    ctx.clients.fetch_add(1, Ordering::Relaxed);
    let mut lines = BufReader::new(s.clone()).lines();
    let mut w = s;
    let mut st = ctx.core.state.subscribe();
    let mut bye = ctx.bye.clone();
    let mut events: Option<broadcast::Receiver<ServerMsg>> = None;
    // Who this is (`hello`): the master password and codes only from the
    // sheets app and the CLI (106).
    let mut who = String::new();
    // The browser session this client is (`hello` "browser").
    let mut browser: Option<u64> = None;
    // What this connection told as a form's server (`fill_page`).
    let mut form_conn: Option<u64> = None;
    let mut form_pid: Option<u32> = None;
    let (rtx, mut rrx) = mpsc::unbounded_channel::<ServerMsg>();
    // The state follows the client's first line (its `hello`), or GREET of
    // silence; the Spectra daemon ("spectra") gets none, ever: it only keeps
    // the service running, nothing of the vault passes it (105).
    let mut greeted = false;
    let mut quiet = false;
    let greet = spectra_rt::time::sleep(GREET);
    let mut greet = std::pin::pin!(greet);
    if w.write_all(ctx.hello.as_bytes()).await.is_ok() {
        loop {
            let out = spectra_rt::select! {
                l = lines.next_line() => match l {
                    Ok(Some(l)) => {
                        let msg = serde_json::from_str::<ClientMsg>(&l);
                        if !std::mem::replace(&mut greeted, true) {
                            quiet = matches!(&msg, Ok(ClientMsg::Hello { client, .. }) if client == "spectra" || client == "browser");
                            if !quiet {
                                let _ = rtx.send(ServerMsg::State {
                                    vault: Box::new(st.borrow_and_update().clone()),
                                });
                            }
                        }
                        match msg {
                            Ok(ClientMsg::Quit) if browser.is_none() => { let _ = ctx.quit.send(()); }
                            // A browser session (115): its own few messages,
                            // in order, and nothing else.
                            Ok(m) if browser.is_some() => {
                                let id = browser.unwrap_or_default();
                                if !ctx.core.browsers.note(id, &m) {
                                    let core = ctx.core.clone();
                                    spectra_rt::spawn(async move { core.browser_msg(id, m).await });
                                }
                            }
                            Ok(m) if m.is_browser() => eprintln!("vault: browser messages come only from a browser session"),
                            // A form's server, for its own process's window only.
                            Ok(ClientMsg::FillPage { url }) => {
                                if let Some(pid) = peer_pid(&w) {
                                    let conn = *form_conn.get_or_insert_with(|| ctx.core.forms.conn());
                                    ctx.core.forms.set(pid, conn, &url);
                                    form_pid = Some(pid);
                                }
                            }
                            // VS1: the asking process decides where it may type.
                            Ok(ClientMsg::FillRequest { class, url, app }) => {
                                let peer = peer_pid(&w);
                                let (core, r) = (ctx.core.clone(), rtx.clone());
                                spectra_rt::spawn(async move {
                                    let out = match core.fill_request(peer, &class, &url, &app).await {
                                        Ok(note) => ServerMsg::Done { op: "fill_request".into(), note },
                                        Err(e) => ServerMsg::Failed { op: "fill_request".into(), error: format!("{e:#}") },
                                    };
                                    let _ = r.send(out);
                                });
                            }
                            Ok(m) => {
                                if let ClientMsg::Hello { client, addon } = &m
                                    && who.is_empty()
                                {
                                    who = client.clone();
                                    if client == "browser" {
                                        match super::super::browser::peer::browser_pid(&w) {
                                            Some(pid) => {
                                eprintln!("{}", super::super::browser::opened(pid, addon));
                                browser = Some(ctx.core.browsers.open(pid, rtx.clone()));
                            }
                                            None => {
                                                eprintln!("vault: a browser client whose browser can't be told: closed");
                                                break;
                                            }
                                        }
                                        continue;
                                    }
                                    if client == "shell" {
                                        events = Some(ctx.core.events.subscribe());
                                    } else if client == "sheets" {
                                        events = Some(ctx.core.sheets.subscribe());
                                        for m in ctx.core.open_sheets() {
                                            let _ = rtx.send(m);
                                        }
                                    } else if client == "app" {
                                        events = Some(ctx.core.app.subscribe());
                                        if ctx.core.accounts_open.swap(false, std::sync::atomic::Ordering::Relaxed) {
                                            let _ = rtx.send(ServerMsg::AccountsOpen);
                                        }
                                        if ctx.core.search_open.swap(false, std::sync::atomic::Ordering::Relaxed) {
                                            let _ = rtx.send(ServerMsg::SearchOpen);
                                        }
                                    }
                                }
                                let (core, r) = (ctx.core.clone(), rtx.clone());
                                let from = who.clone();
                                spectra_rt::spawn(async move { core.handle_from(&from, m, r).await });
                            }
                            Err(_) => eprintln!("vault: a client sent a line it should not"),
                        }
                        continue;
                    }
                    _ => break,
                },
                () = &mut greet, if !greeted => {
                    greeted = true;
                    state(&st.borrow_and_update())
                },
                c = st.changed() => match c {
                    Ok(()) => {
                        let s = state(&st.borrow_and_update());
                        if !greeted || quiet {
                            continue;
                        }
                        s
                    }
                    Err(_) => break,
                },
                r = rrx.recv() => match r {
                    Some(m) => line(&m),
                    None => continue,
                },
                e = event(&mut events) => match e {
                    Some(m) => line(&m),
                    None => continue,
                },
                b = bye.changed() => match b {
                    Ok(()) if *bye.borrow() => line(&ServerMsg::Bye),
                    _ => continue,
                },
            };
            if w.write_all(out.as_bytes()).await.is_err() {
                break;
            }
        }
    }
    if let Some(id) = browser {
        ctx.core.browsers.close(id);
    }
    if let (Some(pid), Some(conn)) = (form_pid, form_conn) {
        ctx.core.forms.gone(pid, conn);
    }
    drop(events);
    if who == "sheets" && !*ctx.bye.borrow() {
        let core = ctx.core.clone();
        spectra_rt::spawn(async move { core.sheets_left().await });
    }
    ctx.clients.fetch_sub(1, Ordering::Relaxed);
}

/// The socket peer's pid (`SO_PEERCRED`).
fn peer_pid(s: &UnixStream) -> Option<u32> {
    use std::os::fd::AsFd;
    let c = rustix::net::sockopt::socket_peercred(s.as_fd()).ok()?;
    Some(c.pid.as_raw_nonzero().get() as u32)
}
