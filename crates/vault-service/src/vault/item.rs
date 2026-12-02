//! A decrypted vault item (105): what a provider hands the service once an
//! account is unlocked. Secret fields stay `Secret`s; names, usernames and
//! URIs are plain (the launcher shows them).

use spectra_vault_core::model::{Field, ItemKind};

use crate::secret::Secret;

#[derive(Debug, Default)]
pub struct Item {
    /// The provider's id (unscoped).
    pub id: String,
    pub name: String,
    pub kind: ItemKind,
    pub favorite: bool,
    pub username: String,
    pub uris: Vec<String>,
    pub password: Option<Secret>,
    pub totp: Option<Secret>,
    pub notes: Option<Secret>,
    pub card_brand: String,
    pub card_number: Option<Secret>,
    pub card_code: Option<Secret>,
    /// OpenSSH private key text.
    pub ssh_private: Option<Secret>,
    pub ssh_public: String,
    pub ssh_fingerprint: String,
    /// Passkeys on a login (105 phase 3; Bitwarden keeps one).
    pub passkeys: Vec<super::passkey::Passkey>,
    /// Each URI's match rule (same order as `uris`; Bitwarden's numbers).
    pub rules: Vec<Option<u8>>,
    /// The Passwords app's facts: folder and collection ids
    /// (unscoped), RFC 3339 dates ("" none), earlier passwords (date,
    /// password; newest first), whether the account may change it.
    pub folder: String,
    pub collections: Vec<String>,
    pub deleted: String,
    pub created: String,
    pub revised: String,
    pub password_changed: String,
    pub history: Vec<(String, Secret)>,
    pub editable: bool,
    /// What the search compares, worked out once per item, so a
    /// keystroke does not parse every URI again.
    pub search_keys: std::sync::OnceLock<SearchKeys>,
}

/// An item's lowercase search keys.
#[derive(Debug, Default)]
pub struct SearchKeys {
    pub name: String,
    pub username: String,
    pub uris: Vec<String>,
    /// `app://<class>` classes.
    pub classes: Vec<String>,
    /// Each web host's main label ("github" for gist.github.com).
    pub mains: Vec<String>,
}

impl Item {
    pub fn keys(&self) -> &SearchKeys {
        self.search_keys.get_or_init(|| SearchKeys {
            name: self.name.to_lowercase(),
            username: self.username.to_lowercase(),
            uris: self.uris.iter().map(|u| u.to_lowercase()).collect(),
            classes: self.uris.iter().filter_map(|u| app_class(u)).collect(),
            mains: self
                .uris
                .iter()
                .filter_map(|u| host(u))
                .map(|h| {
                    let labels: Vec<&str> = h.split('.').collect();
                    let main = labels.len().checked_sub(2).map_or(labels[0], |i| labels[i]);
                    main.to_string()
                })
                .collect(),
        })
    }

    /// A field to copy, type or reveal. `Login` and `Totp` are made by the
    /// caller (they need more than one field or the clock).
    pub fn secret(&self, f: Field) -> Option<Secret> {
        let s = |v: &Option<Secret>| v.as_ref().filter(|s| !s.is_empty()).map(Secret::duplicate);
        let plain = |v: &str| (!v.is_empty()).then(|| Secret::text(v.to_string()));
        match f {
            Field::Password => s(&self.password),
            Field::Username => plain(&self.username),
            Field::Notes => s(&self.notes),
            Field::CardNumber => s(&self.card_number),
            Field::CardCode => s(&self.card_code),
            Field::PublicKey => plain(&self.ssh_public),
            Field::TotpKey => s(&self.totp),
            Field::Totp | Field::Login => None,
        }
    }

    /// The first URI's host, e.g. `mail.example.org`.
    pub fn host(&self) -> String {
        self.uris.iter().find_map(|u| host(u)).unwrap_or_default()
    }

    /// The subtitle under the name: username, card brand and last digits, key type.
    pub fn subtitle(&self) -> String {
        match self.kind {
            ItemKind::Card => {
                let last: String = self
                    .card_number
                    .as_ref()
                    .map(|n| {
                        let d: Vec<char> =
                            n.expose().chars().filter(char::is_ascii_digit).collect();
                        d[d.len().saturating_sub(4)..].iter().collect()
                    })
                    .unwrap_or_default();
                match (self.card_brand.is_empty(), last.is_empty()) {
                    (_, true) => self.card_brand.clone(),
                    (true, false) => format!("•••• {last}"),
                    (false, false) => format!("{} •••• {last}", self.card_brand),
                }
            }
            ItemKind::SshKey => self
                .ssh_public
                .split_whitespace()
                .next()
                .map(|t| t.trim_start_matches("ssh-").to_string())
                .unwrap_or_default(),
            _ => self.username.clone(),
        }
    }
}

/// The host of a URI (`https://a.b:8443/x` → `a.b`; `a.b/x` → `a.b`);
/// `None` for `app://` and other non-web schemes.
pub fn host(uri: &str) -> Option<String> {
    let u = uri.trim();
    let rest = match u.split_once("://") {
        Some((scheme, rest))
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
        {
            rest
        }
        Some(_) => return None,
        None => u,
    };
    let h = rest.split(['/', '?', '#']).next()?;
    let h = h.rsplit_once('@').map_or(h, |(_, h)| h);
    let h = h.split(':').next()?.to_ascii_lowercase();
    (h.contains('.') || h == "localhost").then_some(h)
}

/// The class an `app://<class>` URI names (lowercase).
pub fn app_class(uri: &str) -> Option<String> {
    let (scheme, rest) = uri.trim().split_once("://")?;
    scheme
        .eq_ignore_ascii_case("app")
        .then(|| rest.trim_end_matches('/').to_ascii_lowercase())
        .filter(|c| !c.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_and_classes() {
        assert_eq!(
            host("https://Mail.Example.org:8443/x?y").as_deref(),
            Some("mail.example.org")
        );
        assert_eq!(host("example.org/login").as_deref(), Some("example.org"));
        assert_eq!(host("https://user@a.b").as_deref(), Some("a.b"));
        assert_eq!(host("app://firefox"), None);
        assert_eq!(host("androidapp://com.x"), None);
        assert_eq!(host("nonsense"), None);
        assert_eq!(
            app_class("app://Org.Gnome.Forge/").as_deref(),
            Some("org.gnome.forge")
        );
        assert_eq!(app_class("https://x.y"), None);
        assert_eq!(app_class("app://"), None);
    }

    #[test]
    fn fields_and_subtitles() {
        let card = Item {
            kind: ItemKind::Card,
            card_brand: "Visa".into(),
            card_number: Some(Secret::text("4111 1111 1111 1234".into())),
            ..Default::default()
        };
        assert_eq!(card.subtitle(), "Visa •••• 1234");
        let key = Item {
            kind: ItemKind::SshKey,
            ssh_public: "ssh-ed25519 AAAA me".into(),
            ..Default::default()
        };
        assert_eq!(key.subtitle(), "ed25519");
        assert_eq!(
            key.secret(Field::PublicKey).unwrap().expose(),
            "ssh-ed25519 AAAA me"
        );
        let login = Item {
            username: "alice".into(),
            password: Some(Secret::text("pw".into())),
            uris: vec!["app://x".into(), "https://a.b/c".into()],
            ..Default::default()
        };
        assert_eq!(login.host(), "a.b");
        assert_eq!(login.secret(Field::Password).unwrap().expose(), "pw");
        assert!(login.secret(Field::Notes).is_none());
        assert!(login.secret(Field::Totp).is_none());
    }
}
