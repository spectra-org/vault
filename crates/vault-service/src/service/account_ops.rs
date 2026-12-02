//! The CLI's account requests (105, on the accounts kit since 106):
//! `login` (one round per answer: `login_needs` asks for a second factor
//! or the new-device code), `logout`, `pin`. A login is kept like the
//! accounts page's (`keep_signed_in`); the service stays the only writer
//! of the account files. The accounts page's own steps run in `signin`.

use std::sync::Arc;

use anyhow::anyhow;
use spectra_vault_core::protocol::ServerMsg;

use super::core::Core;
use crate::accounts::valid_name;
use crate::secret::Secret;
use crate::vault::provider::{Factor, LoginOutcome, LoginRequest};

pub fn factor_name(f: Factor) -> &'static str {
    match f {
        Factor::Authenticator => "authenticator",
        Factor::Email => "email",
        Factor::Yubikey => "yubikey",
        Factor::Other(_) => "other",
    }
}

fn factor_from(s: &str) -> Option<Factor> {
    Some(match s {
        "authenticator" => Factor::Authenticator,
        "email" => Factor::Email,
        "yubikey" => Factor::Yubikey,
        _ => return None,
    })
}

pub fn new_device_id() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

pub struct Login {
    pub name: String,
    /// Empty: the listed account's (`spectra-vault login <name>` for a
    /// declared account).
    pub server: String,
    pub email: String,
    pub password: Secret,
    pub factor: Option<String>,
    pub code: String,
    pub device_otp: String,
}

impl Core {
    pub async fn login(self: &Arc<Self>, mut l: Login) -> anyhow::Result<ServerMsg> {
        if !valid_name(&l.name) {
            anyhow::bail!("account names: letters, digits, - _ . (up to 40)");
        }
        if l.server.is_empty() || l.email.is_empty() {
            let r = self.roster();
            let a = r.find(&l.name).ok_or_else(|| {
                anyhow!(
                    "no account {}: spectra-vault login <server> <email> --name {}",
                    l.name,
                    l.name
                )
            })?;
            if l.server.is_empty() {
                l.server = a.str("url").unwrap_or_default().into();
            }
            if l.email.is_empty() {
                l.email = a.str("email").unwrap_or_default().into();
            }
        }
        let server = spectra_vault_core::config::accounts::server_url(&l.server)
            .map_err(|e| anyhow!("server: {e}"))?;
        let factor = match l.factor.as_deref() {
            None | Some("") => None,
            Some(f) => Some(factor_from(f).ok_or_else(|| anyhow!("unknown factor {f}"))?),
        };
        let req = LoginRequest {
            name: l.name.clone(),
            server,
            email: l.email,
            password: l.password,
            device_id: self.device_id(&l.name),
            factor: factor.map(|f| (f, l.code.clone())),
            device_otp: (!l.device_otp.is_empty()).then_some(l.device_otp),
        };
        let provider = self.deps.provider.clone();
        if factor == Some(Factor::Email) && l.code.trim().is_empty() {
            spectra_rt::spawn_blocking(move || provider.send_email_code(&req))
                .await
                .map_err(|_| anyhow!("internal task failed"))??;
            return Ok(ServerMsg::LoginNeeds {
                factors: vec!["email".into()],
                device_otp: false,
            });
        }
        let out = spectra_rt::spawn_blocking(move || provider.login(&req))
            .await
            .map_err(|_| anyhow!("internal task failed"))??;
        Ok(match out {
            LoginOutcome::SecondFactor(f) => ServerMsg::LoginNeeds {
                factors: f.into_iter().map(|f| factor_name(f).to_string()).collect(),
                device_otp: false,
            },
            LoginOutcome::DeviceOtp => ServerMsg::LoginNeeds {
                factors: Vec::new(),
                device_otp: true,
            },
            LoginOutcome::Done(rec, session) => {
                let name = rec.name.clone();
                self.keep_signed_in(*rec, session, false)
                    .await
                    .map_err(|e| match e {
                        "in_config" => {
                            anyhow!("{name} is managed by the config with another server or email")
                        }
                        e => anyhow!("{e}"),
                    })?;
                ServerMsg::Done {
                    op: "login".into(),
                    note: name,
                }
            }
        })
    }

    /// `spectra-vault logout`: an app account is removed, a declared one
    /// signed out (it stays, "Sign in needed").
    pub async fn logout(&self, account: &str) -> anyhow::Result<()> {
        let declared = self.roster().find(account).is_some_and(|a| a.managed());
        let r = if declared {
            self.sign_out(account).await
        } else {
            match self.remove_account(account).await {
                // Keys left by an account no longer listed.
                Err("not_found") => self.sign_out(account).await,
                r => r,
            }
        };
        r.map_err(|e| match e {
            "not_found" => anyhow!("no account {account}"),
            e => anyhow!("{e}"),
        })
    }

    pub async fn set_pin(&self, account: &str, pin: Option<Secret>) -> anyhow::Result<()> {
        let wrapped = match pin {
            Some(p) => {
                anyhow::ensure!(
                    p.expose().chars().count() >= 4,
                    "a PIN has at least 4 characters"
                );
                anyhow::ensure!(
                    self.vault.lock().unwrap().is_open(account),
                    "unlock {account} first"
                );
                // The session is out while a sync runs (up to its timeout).
                let mut tries = 0;
                loop {
                    let r = self
                        .vault
                        .lock()
                        .unwrap()
                        .with_session(account, |s, r| s.wrap_pin(r, &p));
                    match r {
                        Some(w) => break Some(w?),
                        None if tries < 300 && self.vault.lock().unwrap().is_open(account) => {
                            tries += 1;
                            spectra_rt::time::sleep(std::time::Duration::from_millis(100)).await;
                        }
                        None => anyhow::bail!("unlock {account} first"),
                    }
                }
            }
            None => None,
        };
        self.vault.lock().unwrap().set_pin(account, wrapped)?;
        self.publish();
        Ok(())
    }
}
