//! `spectra-vault apps` (114): which apps see which accounts.

use anyhow::bail;
use spectra_vault_core::model::VaultInfo;
use spectra_vault_core::protocol::ClientMsg;

use super::link::Link;

pub const USAGE: &str =
    "usage: spectra-vault apps [<account> <class>|others on|off | forget <class>]";

#[derive(Debug, PartialEq)]
pub enum Apps {
    Show,
    Set {
        account: String,
        /// "" the other apps.
        app: String,
        on: bool,
    },
    Forget(String),
}

pub fn parse(words: &[&String]) -> anyhow::Result<Apps> {
    let w: Vec<&str> = words.iter().map(|s| s.as_str()).collect();
    Ok(match w.as_slice() {
        [] => Apps::Show,
        ["forget", class] => Apps::Forget(class.to_string()),
        [account, app, on @ ("on" | "off")] => Apps::Set {
            account: account.to_string(),
            app: if *app == "others" {
                String::new()
            } else {
                app.to_string()
            },
            on: *on == "on",
        },
        _ => bail!("{USAGE}"),
    })
}

fn print(v: &VaultInfo) {
    for a in &v.accounts {
        let others = if a.apps.others {
            "every other app"
        } else {
            "no other app"
        };
        println!("{}: {others}", a.name);
        for u in &a.apps.apps {
            let on = if u.on { "on " } else { "off" };
            println!("  {on}  {}  ({} fills)", u.class, u.fills);
        }
    }
}

pub async fn run(a: Apps) -> anyhow::Result<()> {
    let mut link = Link::start().await?;
    match a {
        Apps::Show => {}
        Apps::Set { account, app, on } => {
            link.ask(&ClientMsg::Scope { account, app, on }, "scope")
                .await?;
        }
        Apps::Forget(app) => {
            link.ask(&ClientMsg::ScopeForget { app }, "scope").await?;
        }
    }
    // A new link: its first message is the state after the change.
    print(&Link::start().await?.state().await?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> anyhow::Result<Apps> {
        let v: Vec<String> = s.split_whitespace().map(String::from).collect();
        parse(&v.iter().collect::<Vec<_>>())
    }

    #[test]
    fn words() {
        assert_eq!(p("").unwrap(), Apps::Show);
        assert_eq!(
            p("work zen-work on").unwrap(),
            Apps::Set {
                account: "work".into(),
                app: "zen-work".into(),
                on: true
            }
        );
        assert_eq!(
            p("work others off").unwrap(),
            Apps::Set {
                account: "work".into(),
                app: String::new(),
                on: false
            }
        );
        assert_eq!(p("forget zen").unwrap(), Apps::Forget("zen".into()));
        assert!(p("work zen maybe").is_err());
    }
}
