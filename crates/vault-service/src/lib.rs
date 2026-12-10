//! The vault service (105): `spectra-vault serve` holds every account's
//! keys (port `vault::provider`, adapter `bitwarden`), keeps accounts as
//! app state (`accounts`), answers the shell and the CLI over its socket
//! (`service`), copies and types (`output`), serves SSH keys (`ssh`) and
//! locks itself (`lock`). The CLI is `cli`.

pub mod accounts;
pub mod autofill;
pub mod bitwarden;
pub mod browser;
pub mod cli;
pub mod fido;
pub mod fingerprint;
pub mod generator;
pub mod lock;
pub mod output;
pub mod scopes;
pub mod secret;
pub mod service;
pub mod session;
pub mod sheets_app;
pub mod ssh;
pub mod totp;
pub mod vault;
