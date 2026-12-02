//! Test support (105): a throwaway Vaultwarden on 127.0.0.1 and made-up
//! accounts and items in it. Used by the live tests (they run when
//! `SPECTRA_TEST_VAULTWARDEN` names a vaultwarden binary, else skip) and
//! the gallery's fake data. Never points anywhere but 127.0.0.1.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use anyhow::{Context, anyhow};
use bitwarden_crypto::{KeyEncryptable, SymmetricCryptoKey, SymmetricKeyAlgorithm};
use serde_json::{Value, json};

use super::http::{self, Api, CLIENT_ID, DEVICE_TYPE, str_field};
use super::keys;
use crate::secret::Secret;
use crate::vault::provider::Kdf;

pub struct Vaultwarden {
    child: Child,
    pub url: String,
    _dir: tempfile_dir::Dir,
}

mod tempfile_dir {
    /// A temp dir removed on drop (std only; tempfile is a dev-dependency).
    pub struct Dir(pub std::path::PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

impl Drop for Vaultwarden {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|l| l.local_addr())
        .map_or(18223, |a| a.port())
}

impl Vaultwarden {
    /// Starts one when `SPECTRA_TEST_VAULTWARDEN` is set; `None` otherwise.
    pub fn start() -> Option<Self> {
        let bin = std::env::var_os("SPECTRA_TEST_VAULTWARDEN").filter(|v| !v.is_empty())?;
        let port = free_port();
        let mut dir = std::env::temp_dir();
        let mut rnd = [0u8; 6];
        getrandom::fill(&mut rnd).ok()?;
        dir.push(format!(
            "spectra-vw-{}",
            rnd.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ));
        std::fs::create_dir_all(&dir).ok()?;
        let child = Command::new(bin)
            .current_dir(&dir)
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("DATA_FOLDER", &dir)
            .env("ROCKET_ADDRESS", "127.0.0.1")
            .env("ROCKET_PORT", port.to_string())
            .env("WEB_VAULT_ENABLED", "false")
            .env("SIGNUPS_ALLOWED", "true")
            .env("SIGNUPS_VERIFY", "false")
            .env("I_REALLY_WANT_VOLATILE_STORAGE", "true")
            .env("LOG_LEVEL", "error")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let vw = Self {
            child,
            url: format!("http://127.0.0.1:{port}"),
            _dir: tempfile_dir::Dir(PathBuf::from(&dir)),
        };
        for _ in 0..100 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return Some(vw);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        None
    }
}

/// Fast for tests (Vaultwarden's minimum).
pub fn test_kdf() -> Kdf {
    Kdf {
        kind: 0,
        iterations: 100_000,
        memory: None,
        parallelism: None,
    }
}

/// Registers an account (client-side keys, as the web vault does).
pub fn register(server: &str, email: &str, password: &str) -> anyhow::Result<()> {
    register_with(server, email, password, &test_kdf())
}

/// Registers with a given KDF (Argon2id: kind 1, memory MiB, parallelism).
pub fn register_with(server: &str, email: &str, password: &str, kdf: &Kdf) -> anyhow::Result<()> {
    let api = Api::new(server)?;
    let pw = Secret::text(password.into());
    let kdf = kdf.clone();
    let mk = keys::master_key(&pw, email, &kdf)?;
    let (uk, protected) = mk.make_user_key().map_err(|e| anyhow!("{e}"))?;
    let pair = uk.make_key_pair().map_err(|e| anyhow!("{e}"))?;
    let (s, tok) = api.identity_json(
        "/accounts/register/send-verification-email",
        &json!({"email": email, "name": email, "receiveMarketingEmails": false}),
    )?;
    http::ok(s, &tok, "register")?;
    let tok = tok
        .as_str()
        .unwrap_or_default()
        .trim_matches('"')
        .to_string();
    let body = json!({
        "email": email, "emailVerificationToken": tok,
        "masterPasswordHash": keys::server_hash(&mk, &pw), "masterPasswordHint": null,
        "userSymmetricKey": protected.to_string(), "kdf": kdf.kind, "kdfIterations": kdf.iterations, "kdfMemory": kdf.memory, "kdfParallelism": kdf.parallelism,
        "userAsymmetricKeys": {"publicKey": pair.public.to_string(), "encryptedPrivateKey": pair.private.to_string()},
    });
    http::json(
        api.identity_json("/accounts/register/finish", &body),
        "register",
    )
    .map(|_| ())
}

/// A logged-in test account that can write items.
pub struct Writer {
    api: Api,
    token: String,
    user: SymmetricCryptoKey,
    id: String,
    hash: String,
}

pub fn writer(server: &str, email: &str, password: &str) -> anyhow::Result<Writer> {
    let api = Api::new(server)?;
    let pw = Secret::text(password.into());
    let mk = keys::master_key(&pw, email, &test_kdf())?;
    let hash = keys::server_hash(&mk, &pw);
    let t = http::json(
        api.identity_form(
            "/connect/token",
            &[
                ("grant_type", "password"),
                ("username", email),
                ("password", &hash),
                ("scope", "api offline_access"),
                ("client_id", CLIENT_ID),
                ("deviceType", DEVICE_TYPE),
                ("deviceIdentifier", "00000000-0000-4000-8000-00000000test"),
                ("deviceName", "spectra testkit"),
            ],
        ),
        "login",
    )?;
    let user = keys::unwrap_user_key(&mk, &str_field(&t, "Key").context("key")?)?;
    let token = str_field(&t, "access_token").context("token")?;
    let p = http::json(api.get("/accounts/profile", &token), "profile")?;
    Ok(Writer {
        id: str_field(&p, "id").context("id")?,
        api,
        token,
        user,
        hash,
    })
}

impl Writer {
    fn e(&self, s: &str, k: &SymmetricCryptoKey) -> String {
        keys::encrypt_text(s, k).unwrap_or_default()
    }

    fn post(&self, body: Value) -> anyhow::Result<String> {
        let v = http::json(
            self.api.send("POST", "/ciphers", &self.token, &body),
            "add item",
        )?;
        str_field(&v, "id").context("item id")
    }

    /// A login; `own_key` gives it its own item key (as newer clients do).
    pub fn login(
        &self,
        name: &str,
        user: &str,
        pass: &str,
        totp: &str,
        uris: &[&str],
        own_key: bool,
    ) -> anyhow::Result<String> {
        let (wrapped, k) = self.key(own_key);
        let uris: Vec<Value> = uris
            .iter()
            .map(|u| json!({"uri": self.e(u, &k), "match": null}))
            .collect();
        let totp = (!totp.is_empty()).then(|| self.e(totp, &k));
        self.post(json!({"type": 1, "name": self.e(name, &k), "notes": null, "favorite": false,
            "folderId": null, "organizationId": null, "key": wrapped, "encryptedFor": self.id,
            "login": {"username": self.e(user, &k), "password": self.e(pass, &k), "totp": totp, "uris": uris}}))
    }

    pub fn ssh_key(
        &self,
        name: &str,
        private: &str,
        public: &str,
        fingerprint: &str,
    ) -> anyhow::Result<String> {
        let k = self.user.clone();
        self.post(json!({"type": 5, "name": self.e(name, &k), "notes": null, "favorite": false,
            "folderId": null, "organizationId": null, "key": null, "encryptedFor": self.id,
            "sshKey": {"privateKey": self.e(private, &k), "publicKey": self.e(public, &k), "keyFingerprint": self.e(fingerprint, &k)}}))
    }

    pub fn note(&self, name: &str, text: &str) -> anyhow::Result<String> {
        let k = self.user.clone();
        self.post(json!({"type": 2, "name": self.e(name, &k), "notes": self.e(text, &k), "favorite": false,
            "folderId": null, "organizationId": null, "key": null, "encryptedFor": self.id, "secureNote": {"type": 0}}))
    }

    /// A folder; returns its id.
    pub fn folder(&self, name: &str) -> anyhow::Result<String> {
        let k = self.user.clone();
        let v = http::json(
            self.api.send(
                "POST",
                "/folders",
                &self.token,
                &json!({"name": self.e(name, &k)}),
            ),
            "add folder",
        )?;
        str_field(&v, "id").context("folder id")
    }

    fn key(&self, own: bool) -> (Value, SymmetricCryptoKey) {
        if !own {
            return (Value::Null, self.user.clone());
        }
        let ik = SymmetricCryptoKey::make(SymmetricKeyAlgorithm::Aes256CbcHmac);
        let wrapped = ik
            .to_encoded()
            .encrypt_with_key(&self.user)
            .map(|e| e.to_string())
            .unwrap_or_default();
        (Value::String(wrapped), ik)
    }

    /// Turns on authenticator 2FA; returns the base32 seed.
    pub fn enable_totp(&self) -> anyhow::Result<String> {
        let v = http::json(
            self.api.send(
                "POST",
                "/two-factor/get-authenticator",
                &self.token,
                &json!({"masterPasswordHash": self.hash}),
            ),
            "get authenticator",
        )?;
        let seed = str_field(&v, "key").context("seed")?;
        let spec = crate::totp::parse(&seed).context("seed")?;
        let code = crate::totp::code(&spec, crate::totp::now()).code;
        http::json(
            self.api.send(
                "PUT",
                "/two-factor/authenticator",
                &self.token,
                &json!({"key": seed, "token": code, "masterPasswordHash": self.hash}),
            ),
            "enable authenticator",
        )?;
        Ok(seed)
    }
}
