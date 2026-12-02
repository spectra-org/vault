//! The CLI's connection to the service (105); starts one (detached, log in
//! the state dir) when none answers.

use std::time::Duration;

use anyhow::{Context, bail};
use spectra_rt::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, NextLine};
use spectra_rt::net::UnixStream;
use spectra_vault_core::model::VaultInfo;
use spectra_vault_core::protocol::{ClientMsg, ServerMsg, line};
use spectra_vault_core::{launch, paths};

pub struct Link {
    lines: Lines<BufReader<UnixStream>>,
    w: UnixStream,
}

fn socket() -> anyhow::Result<std::path::PathBuf> {
    paths::socket(&paths::env).context("XDG_RUNTIME_DIR is unset")
}

impl Link {
    async fn connect() -> std::io::Result<Link> {
        let s = UnixStream::connect(socket().map_err(std::io::Error::other)?).await?;
        let mut l = Link {
            lines: BufReader::new(s.clone()).lines(),
            w: s,
        };
        l.w.write_all(
            line(&ClientMsg::Hello {
                client: "cli".into(),
                addon: String::new(),
            })
            .as_bytes(),
        )
        .await?;
        Ok(l)
    }

    pub async fn start() -> anyhow::Result<Link> {
        if let Ok(l) = Link::connect().await {
            return Ok(l);
        }
        let bin = launch::service_binary(&paths::env, launch::own_dir().as_deref());
        let log = paths::state_dir(&paths::env)
            .context("HOME is unset")?
            .join("service.log");
        launch::start_service(&paths::env, &bin, &["serve"], &log)?;
        for _ in 0..50 {
            spectra_rt::time::sleep(Duration::from_millis(100)).await;
            if let Ok(l) = Link::connect().await {
                return Ok(l);
            }
        }
        bail!("the service did not start (see vault/service.log in the state dir)")
    }

    async fn next(&mut self) -> anyhow::Result<ServerMsg> {
        loop {
            let l = self
                .lines
                .next_line()
                .await?
                .context("the service closed")?;
            if let Ok(m) = serde_json::from_str::<ServerMsg>(&l) {
                return Ok(m);
            }
        }
    }

    pub async fn state(&mut self) -> anyhow::Result<VaultInfo> {
        loop {
            if let ServerMsg::State { vault } = self.next().await? {
                return Ok(*vault);
            }
        }
    }

    /// Sends `m` and waits for its answer (`op`: the operation's name).
    pub async fn ask(&mut self, m: &ClientMsg, op: &str) -> anyhow::Result<ServerMsg> {
        self.w.write_all(line(m).as_bytes()).await?;
        loop {
            match self.next().await? {
                ServerMsg::Failed { op: o, error } if o == op => bail!("{error}"),
                d @ ServerMsg::Done { .. } => {
                    if matches!(&d, ServerMsg::Done { op: o, .. } if o == op) {
                        return Ok(d);
                    }
                }
                m @ (ServerMsg::Items { .. } | ServerMsg::LoginNeeds { .. }) => return Ok(m),
                _ => {}
            }
        }
    }

    pub async fn quit() -> anyhow::Result<()> {
        let Ok(mut l) = Link::connect().await else {
            println!("no service runs");
            return Ok(());
        };
        l.w.write_all(line(&ClientMsg::Quit).as_bytes()).await?;
        while let Ok(m) = l.next().await {
            if m == ServerMsg::Bye {
                break;
            }
        }
        Ok(())
    }
}
