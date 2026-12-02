//! Declared accounts (106): optional `[[accounts]]` in vault.toml (or
//! `[[vault.accounts]]` in config.toml), merged by the accounts kit,
//! locked in the app ("managed by vault.toml") and "Sign in needed" until a
//! login happened. Only where the account is: name, server, email. The
//! master password never goes into a config: no `password_file` or
//! `password_command` (the vault's keys open with the master password, a
//! PIN or the keyring; a password a command prints would open them for
//! anyone who can run it).

use serde::Deserialize;
use spectra_accounts::{Declared, Fields};

/// The accounts' kind (the only one so far).
pub const KIND: &str = "bitwarden";

/// One `[[accounts]]` entry.
#[derive(Deserialize, schemars::JsonSchema, Debug, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct AccountEntry {
    /// The account's name in the app (letters, digits, - _ ., up to 40).
    pub name: String,
    /// `bitwarden.com`, `bitwarden.eu` or a self-hosted address.
    pub server: String,
    /// The account's email.
    pub email: String,
    /// Refused with a clear word (see the module docs).
    #[serde(default)]
    #[schemars(skip)]
    password: Option<toml::Value>,
    #[serde(default)]
    #[schemars(skip)]
    password_file: Option<toml::Value>,
    #[serde(default)]
    #[schemars(skip)]
    password_command: Option<toml::Value>,
}

/// A server as the user writes it → its address: `bitwarden.com` and
/// `bitwarden.eu` (with or without `vault.`, `https://`), else the address
/// itself, https (http only to localhost).
pub fn server_url(s: &str) -> Result<String, String> {
    let t = s.trim().trim_end_matches('/');
    let bare = t
        .strip_prefix("https://")
        .unwrap_or(t)
        .trim_start_matches("vault.");
    match bare {
        "bitwarden.com" => return Ok("https://vault.bitwarden.com".into()),
        "bitwarden.eu" => return Ok("https://vault.bitwarden.eu".into()),
        _ => {}
    }
    let Some((scheme, rest)) = t.split_once("://") else {
        return Err(format!(
            "not an address: {t:?} (bitwarden.com, bitwarden.eu or https://…)"
        ));
    };
    let host = rest.split(['/', ':']).next().unwrap_or("");
    let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    match scheme {
        _ if host.is_empty() => Err(format!("no host in {t:?}")),
        "https" => Ok(t.to_string()),
        "http" if local => Ok(t.to_string()),
        _ => Err(format!("https only (http only to localhost): {t:?}")),
    }
}

/// An email as the server knows it.
pub fn email(s: &str) -> Option<String> {
    let e = s.trim().to_lowercase();
    (e.len() > 2 && e.contains('@') && !e.contains(char::is_whitespace)).then_some(e)
}

/// 1-40 letters, digits, `-`, `_`, `.`, not starting with `.` (a file
/// name in the state dir).
pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 40
        && !n.starts_with('.')
        && n.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

pub fn validate(list: &[AccountEntry]) -> anyhow::Result<()> {
    for (i, a) in list.iter().enumerate() {
        if a.password.is_some() || a.password_file.is_some() || a.password_command.is_some() {
            anyhow::bail!(
                "vault: accounts: {:?}: the master password never goes into a config (no password, password_file or password_command); sign in with `spectra-vault login {}` or in the app",
                a.name,
                a.name
            );
        }
        if !valid_name(&a.name) {
            anyhow::bail!(
                "vault: accounts: name {:?}: letters, digits, - _ . (up to 40)",
                a.name
            );
        }
        if list[..i].iter().any(|b| b.name == a.name) {
            anyhow::bail!("vault: accounts: {:?} twice", a.name);
        }
        server_url(&a.server).map_err(|e| anyhow::anyhow!("vault: accounts: {}: {e}", a.name))?;
        if email(&a.email).is_none() {
            anyhow::bail!("vault: accounts: {}: email {:?}", a.name, a.email);
        }
    }
    Ok(())
}

/// The kit's view of the entries: kind `bitwarden`, fields `url` (the
/// server's address) and `email`.
pub fn declared(list: &[AccountEntry]) -> Vec<Declared> {
    list.iter()
        .filter_map(|a| {
            let mut fields = Fields::new();
            fields.insert("url".into(), server_url(&a.server).ok()?.into());
            fields.insert("email".into(), email(&a.email)?.into());
            Some(Declared {
                name: a.name.clone(),
                kind: KIND.into(),
                fields,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers() {
        for s in [
            "bitwarden.com",
            "https://vault.bitwarden.com/",
            "vault.bitwarden.com",
        ] {
            assert_eq!(server_url(s).unwrap(), "https://vault.bitwarden.com");
        }
        assert_eq!(
            server_url("bitwarden.eu").unwrap(),
            "https://vault.bitwarden.eu"
        );
        assert_eq!(
            server_url("https://pw.example.org/").unwrap(),
            "https://pw.example.org"
        );
        assert_eq!(
            server_url("http://127.0.0.1:8222").unwrap(),
            "http://127.0.0.1:8222"
        );
        assert!(server_url("http://pw.example.org").is_err());
        assert!(server_url("pw.example.org").is_err());
        assert!(server_url("https://").is_err());
    }

    #[test]
    fn entries_declare_url_and_email() {
        let e = AccountEntry {
            name: "work".into(),
            server: "bitwarden.eu".into(),
            email: " Me@Example.org ".into(),
            ..Default::default()
        };
        validate(std::slice::from_ref(&e)).unwrap();
        let d = declared(&[e]);
        assert_eq!(d[0].kind, "bitwarden");
        assert_eq!(d[0].fields["url"], "https://vault.bitwarden.eu");
        assert_eq!(d[0].fields["email"], "me@example.org");
    }

    #[test]
    fn in_vault_toml_and_what_is_refused() {
        let c = crate::config::parse_vault_toml(
            "[[accounts]]\nname = \"work\"\nserver = \"bitwarden.com\"\nemail = \"me@x.org\"\n",
        )
        .unwrap();
        assert_eq!(c.accounts[0].name, "work");
        for (bad, says) in [
            (
                "password_command = \"pass bw\"\n",
                "never goes into a config",
            ),
            ("password = \"x\"\n", "never goes into a config"),
            ("name = \"work\"\n", "twice"),
        ] {
            let t = format!(
                "[[accounts]]\nname = \"work\"\nserver = \"bitwarden.com\"\nemail = \"me@x.org\"\n[[accounts]]\nname = \"w2\"\nserver = \"bitwarden.com\"\nemail = \"me@x.org\"\n{bad}"
            )
            .replacen("name = \"w2\"\n", if bad.starts_with("name") { "" } else { "name = \"w2\"\n" }, 1);
            let e = format!("{:#}", crate::config::parse_vault_toml(&t).unwrap_err());
            assert!(e.contains(says), "{e}");
        }
        let e = crate::config::parse_vault_toml(
            "[[accounts]]\nname = \"a b\"\nserver = \"bitwarden.com\"\nemail = \"me@x.org\"\n",
        )
        .unwrap_err();
        assert!(format!("{e:#}").contains("letters"));
    }
}
