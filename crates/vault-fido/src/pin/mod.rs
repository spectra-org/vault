//! PIN/UV auth (TW1, 105): clientPIN protocols 1 and 2 and read-only
//! credential management, so libfido2's tools (`fido2-assert -v`,
//! `fido2-token -L -k`, as teams-for-linux runs them) work with the vault's
//! key. The PIN is checked by the caller (the vault's own PIN or master
//! password); this module only does the protocol.

pub mod client_pin;
pub mod cred_mgmt;
pub mod crypto;
pub mod session;

pub use client_pin::ClientPin;
pub use cred_mgmt::{CredMgmt, RkCred};
pub use crypto::Protocol;
pub use session::Session;
