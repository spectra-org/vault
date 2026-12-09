//! `spectra-vault` (105): see `cli::USAGE`.

use std::sync::Arc;

use anyhow::Context;
use spectra_vault::accounts::JsonStore;
use spectra_vault::cli::{self, Cmd};
use spectra_vault::output::clipboard::WlCopy;
use spectra_vault::output::typer::{Hyprctl, Wtype};
use spectra_vault::service::{self, Deps};
use spectra_vault::sheets_app::QsSheets;
use spectra_vault_core::{config, paths};

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = cli::parse(args).and_then(|cmd| {
        spectra_rt::block_on(async move {
            match cmd {
                Cmd::Serve => serve().await,
                other => cli::run(other).await,
            }
        })
    });
    match r {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("spectra-vault: {e:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Resolves on SIGTERM or SIGINT.
fn signal_shutdown() -> anyhow::Result<std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>> {
    use spectra_rt::stream::StreamExt;
    let mut sigs =
        async_signal::Signals::new([async_signal::Signal::Term, async_signal::Signal::Int])?;
    Ok(Box::pin(async move {
        sigs.next().await;
    }))
}

async fn serve() -> anyhow::Result<()> {
    let state = paths::state_dir(&paths::env).context("HOME is unset")?;
    // One service per state dir too: two services on two
    // sockets (a shell with SPECTRA_SOCKET, a terminal without) would each
    // save their own idea of accounts.json and drop the other's PIN.
    let _state_lock = spectra_vault::accounts::lock_dir(&state)?;
    service::serve(service::Opts {
        socket: paths::socket(&paths::env).context("XDG_RUNTIME_DIR is unset")?,
        ssh_socket: paths::ssh_socket(&paths::env),
        store: Arc::new(JsonStore::new(state.clone())),
        deps: Deps {
            provider: Arc::new(spectra_vault::bitwarden::Bitwarden),
            clipboard: Arc::new(WlCopy),
            typer: Arc::new(Wtype),
            focus: Arc::new(Hyprctl),
            keyring: Arc::new(spectra_secret::Keyring::session("Spectra vault")),
            sheets_app: Arc::new(QsSheets::new(&state)),
            reader: Arc::new(spectra_vault::fingerprint::Fprintd::system()),
        },
        source: Box::new(|| config::source(&paths::env)),
        shutdown: signal_shutdown()?,
        session: true,
    })
    .await
}
