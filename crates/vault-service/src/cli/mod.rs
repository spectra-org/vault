//! `spectra-vault` (105): the service and its command line. Arguments are
//! read by hand (a handful of words, as the other apps). Secrets are only
//! ever asked for on the terminal (no echo) or read from stdin, never
//! taken as arguments.

mod app;
mod apps;
mod link;

use anyhow::{Context, bail};
use spectra_vault_core::model::{Status, VaultInfo};
use spectra_vault_core::paths;
use spectra_vault_core::protocol::{ClientMsg, Method, ServerMsg};

use link::Link;
use spectra_servicekit::prompt::prompt;

pub const USAGE: &str = "\
spectra-vault: Spectra's password vault and its service (105)

usage: spectra-vault <command>
  serve                       run the service (the shell and this CLI start it)
  login <server> <email> [--name <n>] | login <name>
                              add a Bitwarden or Vaultwarden account, or sign
                              in one vault.toml declares (asks for
                              the master password and a second factor)
  logout <name>               sign out and forget an account (keys, cache,
                              PIN, keyring entry; one vault.toml declares stays)
  accounts                    the accounts, where they come from, signed in or not
  accounts open               the Passwords app on its accounts page
  apps [<account> <class>|others on|off | forget <class>]
                              which apps see which account in autofill (114)
  app [open|toggle|close|quit] [--qs <path>] [--shell-dir <dir>]
                              the Passwords app (its own window; open by default)
  unlock [<name>] [--pin]     unlock (all locked accounts without a name)
  lock [<name>] [--forget]    lock one account, or all; --forget also drops the
                              keys kept for a finger unlock
  pin set|clear <name>        a PIN for quick unlocks (the account must be open)
  status                      accounts, locked or not, last sync
  sync                        sync the open accounts now
  fill                        fill a login into the focused window (asks
                              which one; as the spectra:vault_fill hotkey)
  list [<search>]             item names (never secrets)
  ssh-socket                  the SSH agent's socket (for SSH_AUTH_SOCK)
  quit                        lock everything and stop the service

config: SPECTRA_VAULT_CONFIG, else ~/.config/spectra/vault.toml, else the
[vault] table of Spectra's ~/.config/spectra/config.toml
";

#[derive(Debug, PartialEq)]
pub enum Cmd {
    Serve,
    Login {
        server: String,
        email: String,
        name: String,
    },
    Logout(String),
    Unlock {
        name: Option<String>,
        pin: bool,
    },
    Lock {
        name: Option<String>,
        forget: bool,
    },
    Pin {
        name: String,
        set: bool,
    },
    Status,
    Accounts,
    AccountsOpen,
    App(spectra_qsapp::Args),
    Apps(apps::Apps),
    Sync,
    Fill,
    List(String),
    SshSocket,
    Quit,
    Help,
}

fn default_name(server: &str) -> String {
    let host = crate::bitwarden::http::server_host(server);
    let first = host
        .split('.')
        .find(|l| !matches!(*l, "vault" | "www" | "bw" | "pass"))
        .unwrap_or("vault");
    first
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

/// Opens the Passwords app (the autofill bubble's "Passwords" row).
pub fn app_open() -> anyhow::Result<()> {
    app::run(spectra_qsapp::Args {
        verb: spectra_qsapp::Verb::Open,
        qs: None,
        shell_dir: None,
    })
}

pub fn parse(args: Vec<String>) -> anyhow::Result<Cmd> {
    let mut it = args.into_iter();
    let Some(cmd) = it.next() else {
        return Ok(Cmd::Help);
    };
    let rest: Vec<String> = it.collect();
    let flag = |f: &str| rest.iter().any(|a| a == f);
    let value = |f: &str| {
        rest.iter()
            .position(|a| a == f)
            .and_then(|i| rest.get(i + 1))
            .cloned()
    };
    let words: Vec<&String> = {
        let mut skip = false;
        rest.iter()
            .filter(|a| {
                if skip {
                    skip = false;
                    return false;
                }
                if a.as_str() == "--name" {
                    skip = true;
                    return false;
                }
                !a.starts_with("--")
            })
            .collect()
    };
    Ok(match cmd.as_str() {
        "-h" | "--help" | "help" => Cmd::Help,
        "serve" => Cmd::Serve,
        "login" => match (words.first(), words.get(1)) {
            (Some(server), Some(email)) => Cmd::Login {
                server: server.to_string(),
                email: email.to_string(),
                name: value("--name").unwrap_or_else(|| default_name(server)),
            },
            // An account vault.toml declares (or one signed out): its own
            // server and email.
            (Some(name), None) if !name.contains(['/', ':', '@']) => Cmd::Login {
                server: String::new(),
                email: String::new(),
                name: name.to_string(),
            },
            _ => bail!("usage: spectra-vault login <server> <email> [--name <n>] | login <name>"),
        },
        "accounts" if words.first().is_some_and(|w| *w == "open") => Cmd::AccountsOpen,
        "accounts" => Cmd::Accounts,
        "apps" => Cmd::Apps(apps::parse(&words)?),
        "logout" => Cmd::Logout(
            words
                .first()
                .context("usage: spectra-vault logout <name>")?
                .to_string(),
        ),
        "unlock" => Cmd::Unlock {
            name: words.first().map(|s| s.to_string()),
            pin: flag("--pin"),
        },
        "lock" => Cmd::Lock {
            name: words.first().map(|s| s.to_string()),
            forget: flag("--forget"),
        },
        "pin" => match (words.first().map(|s| s.as_str()), words.get(1)) {
            (Some(op @ ("set" | "clear")), Some(n)) => Cmd::Pin {
                name: n.to_string(),
                set: op == "set",
            },
            _ => bail!("usage: spectra-vault pin set|clear <name>"),
        },
        "status" => Cmd::Status,
        "sync" => Cmd::Sync,
        "fill" => Cmd::Fill,
        "app" => Cmd::App(spectra_qsapp::Args::parse(rest.clone())?),
        "list" => Cmd::List(words.first().map(|s| s.to_string()).unwrap_or_default()),
        "ssh-socket" => Cmd::SshSocket,
        "quit" => Cmd::Quit,
        other => bail!("unknown command {other:?}\n\n{USAGE}"),
    })
}

fn print_status(v: &VaultInfo) {
    if v.accounts.is_empty() {
        println!("no accounts (spectra-vault login <server> <email>)");
    }
    for a in &v.accounts {
        let st = match a.status {
            Status::Unlocked => "unlocked",
            Status::Locked => "locked",
        };
        let synced = if a.synced == 0 {
            "never synced".to_string()
        } else {
            let ago = crate::totp::now().saturating_sub(a.synced) / 60;
            format!("synced {ago} min ago")
        };
        let pin = if a.pin { ", PIN" } else { "" };
        println!(
            "{}  {} on {}  {st}{pin}, {} items, {synced}",
            a.name, a.email, a.server, a.items
        );
        if let Some(e) = &a.error {
            println!("  {e}");
        }
    }
    if v.ssh {
        println!("ssh agent: on");
    }
}

fn print_accounts(v: &VaultInfo) {
    if v.accounts.is_empty() {
        println!("no accounts (spectra-vault login <server> <email>)");
    }
    for a in &v.accounts {
        let from = if a.source == "config" {
            format!("managed by {}", a.managed_by)
        } else {
            "added here".into()
        };
        let login = match a.login.as_str() {
            "ok" => "signed in",
            _ => "sign in needed",
        };
        println!("{}  {} on {}  {from}, {login}", a.name, a.email, a.server);
    }
}

async fn login(server: String, email: String, name: String) -> anyhow::Result<()> {
    let who = if email.is_empty() { &name } else { &email };
    let password = prompt(&format!("Master password for {who}: "), true)?;
    let mut link = Link::start().await?;
    let mut factor: Option<String> = None;
    let mut code = String::new();
    let mut device_otp = String::new();
    loop {
        let m = ClientMsg::Login {
            name: name.clone(),
            server: server.clone(),
            email: email.clone(),
            password: password.trim_end_matches(['\n', '\r']).to_string(),
            factor: factor.clone(),
            code: std::mem::take(&mut code),
            device_otp: std::mem::take(&mut device_otp),
        };
        match link.ask(&m, "login").await? {
            ServerMsg::Done { note, .. } => {
                println!("logged in as {note}; unlocked and synced");
                return Ok(());
            }
            ServerMsg::LoginNeeds {
                device_otp: true, ..
            } => {
                device_otp = prompt("New device: the code the server emailed you: ", false)?
                    .trim()
                    .to_string();
            }
            ServerMsg::LoginNeeds { factors, .. } => {
                let pick = if factors.len() == 1 || factor.is_some() {
                    factor.clone().unwrap_or_else(|| factors[0].clone())
                } else {
                    let a = prompt(&format!("Second factor ({}): ", factors.join(", ")), false)?;
                    a.trim().to_string()
                };
                if factor.as_deref() != Some(&pick) && pick == "email" {
                    // First ask the server to send it.
                    factor = Some(pick);
                    continue;
                }
                factor = Some(pick.clone());
                code = prompt(&format!("{pick} code: "), false)?.trim().to_string();
            }
            other => bail!("unexpected reply {other:?}"),
        }
    }
}

pub async fn run(cmd: Cmd) -> anyhow::Result<()> {
    match cmd {
        Cmd::Help | Cmd::Serve => print!("{USAGE}"),
        Cmd::SshSocket => println!(
            "{}",
            paths::ssh_socket(&paths::env)
                .context("XDG_RUNTIME_DIR is unset")?
                .display()
        ),
        Cmd::Login {
            server,
            email,
            name,
        } => login(server, email, name).await?,
        Cmd::Logout(n) => {
            Link::start()
                .await?
                .ask(&ClientMsg::Logout { account: n.clone() }, "logout")
                .await?;
            println!("{n}: logged out");
        }
        Cmd::Unlock { name, pin } => {
            let mut link = Link::start().await?;
            let state = link.state().await?;
            let names: Vec<String> = match name {
                Some(n) => vec![n],
                None => state
                    .accounts
                    .iter()
                    .filter(|a| a.status == Status::Locked && a.login != "needed")
                    .map(|a| a.name.clone())
                    .collect(),
            };
            for n in names {
                let what = if pin { "PIN" } else { "master password" };
                let secret = prompt(&format!("{what} for {n}: "), true)?;
                link.ask(
                    &ClientMsg::Unlock {
                        account: n.clone(),
                        secret: secret.trim_end_matches(['\n', '\r']).to_string(),
                        method: if pin { Method::Pin } else { Method::Password },
                    },
                    "unlock",
                )
                .await?;
                println!("{n}: unlocked");
            }
        }
        Cmd::Lock { name, forget } => {
            Link::start()
                .await?
                .ask(
                    &ClientMsg::Lock {
                        account: name,
                        forget,
                    },
                    "lock",
                )
                .await?;
        }
        Cmd::Pin { name, set } => {
            let pin = if set {
                Some(
                    prompt(&format!("New PIN for {name}: "), true)?
                        .trim()
                        .to_string(),
                )
            } else {
                None
            };
            Link::start()
                .await?
                .ask(&ClientMsg::Pin { account: name, pin }, "pin")
                .await?;
        }
        Cmd::Status => print_status(&Link::start().await?.state().await?),
        Cmd::Accounts => print_accounts(&Link::start().await?.state().await?),
        Cmd::AccountsOpen => app::open_accounts().await?,
        Cmd::Apps(a) => apps::run(a).await?,
        Cmd::App(a) => app::run(a)?,
        Cmd::Fill => {
            if let ServerMsg::Done { note, .. } =
                Link::start().await?.ask(&ClientMsg::Fill, "fill").await?
                && !note.is_empty()
            {
                println!("{note}");
            }
        }
        Cmd::Sync => {
            Link::start().await?.ask(&ClientMsg::Sync, "sync").await?;
        }
        Cmd::List(q) => {
            let reply = Link::start()
                .await?
                .ask(
                    &ClientMsg::Search {
                        query: q,
                        app: String::new(),
                        limit: Some(200),
                    },
                    "search",
                )
                .await?;
            if let ServerMsg::Items { items, .. } = reply {
                for i in items {
                    println!("{}  {}  {}", i.id, i.name, i.subtitle);
                }
            }
        }
        Cmd::Quit => Link::quit().await?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> anyhow::Result<Cmd> {
        parse(s.split_whitespace().map(String::from).collect())
    }

    #[test]
    fn commands() {
        assert_eq!(
            p("login https://vault.example.org me@x").unwrap(),
            Cmd::Login {
                server: "https://vault.example.org".into(),
                email: "me@x".into(),
                name: "example".into()
            }
        );
        assert_eq!(
            p("login http://127.0.0.1:8222 me@x --name work").unwrap(),
            Cmd::Login {
                server: "http://127.0.0.1:8222".into(),
                email: "me@x".into(),
                name: "work".into()
            }
        );
        assert_eq!(
            p("unlock --pin").unwrap(),
            Cmd::Unlock {
                name: None,
                pin: true
            }
        );
        assert_eq!(
            p("pin set work").unwrap(),
            Cmd::Pin {
                name: "work".into(),
                set: true
            }
        );
        assert_eq!(
            p("lock work --forget").unwrap(),
            Cmd::Lock {
                name: Some("work".into()),
                forget: true
            }
        );
        assert!(p("pin work").is_err());
        assert_eq!(
            p("login work").unwrap(),
            Cmd::Login {
                server: String::new(),
                email: String::new(),
                name: "work".into()
            }
        );
        assert!(p("login https://x").is_err());
        assert!(p("login").is_err());
        assert_eq!(p("accounts").unwrap(), Cmd::Accounts);
        assert_eq!(p("accounts open").unwrap(), Cmd::AccountsOpen);
        assert_eq!(p("").unwrap(), Cmd::Help);
        assert!(p("dance").is_err());
    }
}
