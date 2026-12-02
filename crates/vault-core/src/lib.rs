//! The vault app's core (105): what the vault service and its clients
//! share. `model`: the wire types; `config`: vault.toml, or the `[vault]`
//! table of Spectra's config.toml; `protocol`: the service socket's
//! messages; `paths` and `launch`: where things are and how the service is
//! started. No crypto and no secret store here (the daemon may link it).

pub mod accounts;
pub mod browser;
pub mod config;
pub mod launch;
pub mod library;
pub mod model;
pub mod paths;
pub mod protocol;
pub mod sheet;

pub use config::Config;
