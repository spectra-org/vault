//! `spectra-vault app`: the Passwords app is its own
//! Quickshell process, `qs -p <shell dir>/vault-app.qml` (shell
//! in the repo, share/spectra-vault/shell in the package), asked over IPC
//! target `vaultapp` or started detached; the work is the kit's
//! (spectra-qsapp, as music and calendar). The app gets `SPECTRA_VAULT`
//! (this binary) to start the service when none answers.

use anyhow::Context;
use spectra_vault_core::paths;

pub const SPEC: spectra_qsapp::Spec = spectra_qsapp::Spec {
    name: "Passwords app",
    entry: "vault-app.qml",
    target: "vaultapp",
    shell_id: "spectra-vault",
    shell_dir_env: "SPECTRA_VAULT_SHELL",
    beside: &["../share/spectra-vault/shell", "../../shell"],
    fallback: "shell",
    service_env: "SPECTRA_VAULT",
};

/// Runs `app …`; the app's output goes to `app.log` in the vault state dir.
pub fn run(args: spectra_qsapp::Args) -> anyhow::Result<()> {
    let log = paths::state_dir(&paths::env)
        .context("HOME is unset; set XDG_STATE_HOME")?
        .join("app.log");
    spectra_qsapp::command(&SPEC, args, &log)
}

/// `spectra-vault accounts open`: the service keeps "show the accounts
/// page" for the app (a running one gets it at once, a starting one when
/// it connects), then the app opens.
pub async fn open_accounts() -> anyhow::Result<()> {
    super::link::Link::start()
        .await?
        .ask(
            &spectra_vault_core::protocol::ClientMsg::AccountsOpen,
            "accounts_open",
        )
        .await?;
    run(spectra_qsapp::Args {
        verb: spectra_qsapp::Verb::Open,
        qs: None,
        shell_dir: None,
    })
}
