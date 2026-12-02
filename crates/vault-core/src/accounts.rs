//! The accounts page's wire parts (106, the accounts kit's shapes): the
//! running sign-in (`state.vault.signin`), the last connection test
//! (`state.vault.check`) and the add form. The form carries the master
//! password, so the service takes it only from the vault's own sheets app
//! or the CLI, never from the shell.

use std::fmt;

use serde::{Deserialize, Serialize};

pub use spectra_accounts::wire::{CheckView as VaultCheck, SignInView as VaultSignIn};

/// What the add steps (or Sign in again) send: Server (`bitwarden.com`,
/// `bitwarden.eu` or an address) → email and master password; the second
/// factor follows as the sign-in's steps. `Debug` leaves out the password.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultAccountForm {
    /// `bitwarden` (also when empty).
    pub kind: String,
    pub name: String,
    pub server: String,
    pub email: String,
    /// The master password (none: the sign-in asks for it as a step).
    pub password: Option<String>,
}

impl fmt::Debug for VaultAccountForm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultAccountForm")
            .field("kind", &self.kind)
            .field("name", &self.name)
            .field("server", &self.server)
            .field("password", &self.password.as_ref().map(|_| "<hidden>"))
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_form_hides_its_password_and_email() {
        let f: VaultAccountForm = serde_json::from_str(
            r#"{"name":"work","server":"bitwarden.eu","email":"me@x.org","password":"hunter2"}"#,
        )
        .unwrap();
        assert_eq!(f.password.as_deref(), Some("hunter2"));
        let d = format!("{f:?}");
        assert!(!d.contains("hunter2") && !d.contains("me@x.org"), "{d}");
    }
}
