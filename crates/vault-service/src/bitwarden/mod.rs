//! The Bitwarden adapter (105) behind `VaultProvider`: bitwarden.com,
//! bitwarden.eu, self-hosted Bitwarden and Vaultwarden. Crypto from
//! `bitwarden-crypto` (GPL-3.0 option), HTTP our own (`http`).

pub mod check;
mod ciphers;
pub mod http;
pub mod keys;
pub(crate) mod passkeys;
mod save;
mod session;
pub mod testkit;
mod write;

#[cfg(test)]
mod live_tests;

use anyhow::{Context, anyhow};
use serde_json::{Value, json};

use crate::vault::provider::{
    AccountRecord, Factor, LoginOutcome, LoginRequest, Proof, Session, VaultProvider,
};
use http::{Api, CLIENT_ID, DEVICE_TYPE, field, str_field};
pub use session::BwSession;

pub struct Bitwarden;

fn prelogin(api: &Api, email: &str) -> anyhow::Result<crate::vault::provider::Kdf> {
    let v = http::json(
        api.identity_json("/accounts/prelogin", &json!({ "email": email })),
        "prelogin",
    )?;
    Ok(keys::kdf_from(&v))
}

/// The factors a "two factor required" reply offers.
fn factors(v: &Value) -> Vec<Factor> {
    let mut out: Vec<Factor> = Vec::new();
    if let Some(o) = field(v, "TwoFactorProviders2").as_object() {
        out.extend(
            o.keys()
                .filter_map(|k| k.parse().ok())
                .map(Factor::from_code),
        );
    }
    if out.is_empty()
        && let Some(a) = field(v, "TwoFactorProviders").as_array()
    {
        out.extend(a.iter().filter_map(|x| {
            x.as_u64()
                .map(|n| n as u8)
                .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
                .map(Factor::from_code)
        }));
    }
    out.sort_by_key(|f| f.code());
    out.dedup();
    out
}

impl VaultProvider for Bitwarden {
    fn login(&self, req: &LoginRequest) -> anyhow::Result<LoginOutcome> {
        let api = Api::new(&req.server)?;
        let email = req.email.trim().to_lowercase();
        let kdf = prelogin(&api, &email)?;
        let mk = keys::master_key(&req.password, &email, &kdf)?;
        let hash = keys::server_hash(&mk, &req.password);
        let mut form: Vec<(&str, &str)> = vec![
            ("grant_type", "password"),
            ("username", &email),
            ("password", &hash),
            ("scope", "api offline_access"),
            ("client_id", CLIENT_ID),
            ("deviceType", DEVICE_TYPE),
            ("deviceIdentifier", &req.device_id),
            ("deviceName", "Spectra vault"),
        ];
        let code;
        let provider;
        if let Some((f, c)) = &req.factor {
            code = c.trim().to_string();
            provider = f.code().to_string();
            form.extend([
                ("twoFactorToken", code.as_str()),
                ("twoFactorProvider", provider.as_str()),
                ("twoFactorRemember", "0"),
            ]);
        }
        if let Some(otp) = &req.device_otp {
            form.push(("newDeviceOtp", otp.trim()));
        }
        let (s, v) = api.identity_form("/connect/token", &form)?;
        if s == 400 {
            let f = factors(&v);
            if !f.is_empty() {
                return Ok(LoginOutcome::SecondFactor(f));
            }
            let desc = str_field(&v, "error_description")
                .unwrap_or_default()
                .to_lowercase();
            if desc.contains("new device") {
                return Ok(LoginOutcome::DeviceOtp);
            }
        }
        http::ok(s, &v, "login")?;
        let wrapped = str_field(&v, "Key").ok_or_else(|| {
            anyhow!(
                "the server gave no user key (key connector or SSO accounts are not supported yet)"
            )
        })?;
        let user = keys::unwrap_user_key(&mk, &wrapped)?;
        let private_wrapped = str_field(&v, "PrivateKey");
        let private = match &private_wrapped {
            Some(p) => Some(keys::private_key(p, &user)?),
            None => None,
        };
        let refresh = str_field(&v, "refresh_token")
            .map(|r| keys::encrypt_text(&r, &user))
            .transpose()?;
        let access = str_field(&v, "access_token").map(crate::secret::Secret::text);
        let rec = AccountRecord {
            name: req.name.clone(),
            server: http::check_server(&req.server)?,
            email,
            kdf,
            device_id: req.device_id.clone(),
            user_key: wrapped,
            private_key: private_wrapped,
            refresh,
            pin: None,
            synced: 0,
        };
        Ok(LoginOutcome::Done(
            Box::new(rec),
            Box::new(BwSession {
                api,
                user,
                private,
                access,
            }),
        ))
    }

    fn send_email_code(&self, req: &LoginRequest) -> anyhow::Result<()> {
        let api = Api::new(&req.server)?;
        let email = req.email.trim().to_lowercase();
        let kdf = prelogin(&api, &email)?;
        let mk = keys::master_key(&req.password, &email, &kdf)?;
        let body = json!({
            "email": email,
            "masterPasswordHash": keys::server_hash(&mk, &req.password),
            "deviceIdentifier": req.device_id,
        });
        http::json(
            api.send("POST", "/two-factor/send-email-login", "", &body),
            "sending the email code",
        )
        .map(|_| ())
    }

    fn unlock(&self, rec: &AccountRecord, proof: Proof) -> anyhow::Result<Box<dyn Session>> {
        let user = match proof {
            Proof::Password(p) => {
                let mk = keys::master_key(p, &rec.email, &rec.kdf)?;
                keys::unwrap_user_key(&mk, &rec.user_key)?
            }
            Proof::Pin(p) => {
                let wrapped = rec.pin.as_deref().ok_or_else(|| anyhow!("no PIN set"))?;
                let pk = keys::pin_key(p, &rec.email, &rec.kdf)?;
                keys::unwrap_with_pin(&pk, wrapped)?
            }
            Proof::UserKey(k) => keys::key_from_b64(k)?,
        };
        let private = match &rec.private_key {
            Some(p) => Some(keys::private_key(p, &user).context("the account's private key")?),
            None => None,
        };
        Ok(Box::new(BwSession {
            api: Api::new(&rec.server)?,
            user,
            private,
            access: None,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_factor_replies() {
        let v = json!({"error":"invalid_grant","TwoFactorProviders":["1","0"],"TwoFactorProviders2":{"0":null,"1":{"Email":"a***@x"}}});
        assert_eq!(factors(&v), [Factor::Authenticator, Factor::Email]);
        let v = json!({"TwoFactorProviders":[0]});
        assert_eq!(factors(&v), [Factor::Authenticator]);
        assert!(factors(&json!({"error":"invalid_grant"})).is_empty());
    }
}
