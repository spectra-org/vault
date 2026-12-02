//! The vault's sign-in behind the kit's `LoginFlow` (105, 106), over the
//! `VaultProvider` port. Login (a server round trip that makes the
//! account): the master password (from the form, else asked) → the server
//! → a second factor when it wants one (several offered: a `Choose` step;
//! the authenticator app's code, or an emailed code (`send` emails it
//! again)), or the new-device code bitwarden.com emails → done: the
//! account's keys and an open session, handed to the service through
//! `Slot` (they never pass the kit: nothing of them goes to the keyring).
//! Unlock (local, the account's keys): the master password only.
//!
//! The flow runs on a thread of its own (the kit's `run::start`), so the
//! provider's blocking calls are made right here.

use std::sync::{Arc, Mutex};

use spectra_accounts::flow::{
    FlowError, Form, Input, Io, LoginFlow, Method, Purpose, SignedIn, Step,
};
use spectra_rt::BoxFuture;
use spectra_vault_core::config::accounts::{email, server_url};

use crate::secret::Secret;
use crate::vault::provider::{
    AccountRecord, Factor, LoginOutcome, LoginRequest, Proof, Session, VaultProvider,
};

/// Where a finished sign-in leaves the account's keys and open session.
pub type Slot = Arc<Mutex<Option<(AccountRecord, Box<dyn Session>)>>>;

/// Wrong codes before the sign-in gives up.
const TRIES: usize = 5;

pub struct BitwardenFlow {
    pub provider: Arc<dyn VaultProvider>,
    /// The device id to log in with (kept per account: no new "new
    /// device" mail on every sign-in).
    pub device_id: String,
    /// Unlock: the account's keys.
    pub rec: Option<AccountRecord>,
    pub out: Slot,
}

/// A provider error as a kind (never its text: it may echo the server).
pub fn kind_of(e: &anyhow::Error) -> &'static str {
    let m = format!("{e:#}").to_lowercase();
    let has = |w: &[&str]| w.iter().any(|x| m.contains(x));
    if has(&["https only", "not a url", "no host"]) {
        "bad_url"
    } else if has(&["key connector", "no user key"]) {
        "unsupported"
    } else if has(&[
        "two factor",
        "two-factor",
        "totp",
        "invalid code",
        "code is invalid",
    ]) {
        "code"
    } else if has(&[
        "username or password",
        "password is incorrect",
        "wrong master password",
        "invalid_grant",
        "invalid_username",
    ]) {
        "auth"
    } else if has(&[
        "connect",
        "dns",
        "resolve",
        "timed out",
        "timeout",
        "io error",
        "network",
    ]) {
        "network"
    } else {
        "server"
    }
}

fn factor_word(f: Factor) -> Option<&'static str> {
    match f {
        Factor::Authenticator => Some("authenticator"),
        Factor::Email => Some("email"),
        _ => None,
    }
}

/// The step's `code_kind` for a factor.
fn code_kind(f: Factor) -> &'static str {
    match f {
        Factor::Email => "email",
        _ => "totp",
    }
}

fn blocking<T>(r: anyhow::Result<T>) -> Result<T, FlowError> {
    r.map_err(|e| FlowError(kind_of(&e)))
}

impl BitwardenFlow {
    /// Asks for one code (`kind`, `hint`); for an emailed code a `send`
    /// choice emails it again.
    async fn code(
        &self,
        io: &mut Io,
        req: &LoginRequest,
        kind: &str,
        hint: &str,
    ) -> Result<String, FlowError> {
        io.show(Step::Code {
            kind: kind.into(),
            hint: hint.into(),
        });
        loop {
            match io.next().await? {
                Input::Code(c) if !c.trim().is_empty() => {
                    io.show(Step::Checking);
                    return Ok(c.trim().to_string());
                }
                Input::Choose(c) if c == "send" && kind == "email" => {
                    blocking(self.provider.send_email_code(req))?;
                    io.show(Step::Code {
                        kind: kind.into(),
                        hint: format!("sent again to {}", req.email),
                    });
                }
                _ => {}
            }
        }
    }

    async fn login(
        &self,
        form: Form,
        io: &mut Io,
        password: Secret,
    ) -> Result<SignedIn, FlowError> {
        let server =
            server_url(form.field("url").unwrap_or_default()).map_err(|_| FlowError("bad_url"))?;
        let mail = email(form.field("email").unwrap_or_default()).ok_or(FlowError("empty"))?;
        let mut req = LoginRequest {
            name: form.name.clone(),
            server,
            email: mail.clone(),
            password,
            device_id: self.device_id.clone(),
            factor: None,
            device_otp: None,
        };
        let mut wrong = 0;
        loop {
            io.show(Step::Checking);
            let out = match self.provider.login(&req) {
                // A wrong second factor: Vaultwarden says so as an error.
                Err(e) if req.factor.is_some() && kind_of(&e) == "code" => {
                    LoginOutcome::SecondFactor(vec![req.factor.as_ref().unwrap().0])
                }
                r => blocking(r)?,
            };
            match out {
                LoginOutcome::Done(rec, session) => {
                    let host = crate::bitwarden::http::server_host(&rec.server);
                    *self.out.lock().unwrap() = Some((*rec, session));
                    return Ok(SignedIn {
                        server: Some(host),
                        ..Default::default()
                    });
                }
                LoginOutcome::SecondFactor(offered) => {
                    let again = req.factor.is_some();
                    if again {
                        wrong += 1;
                        if wrong >= TRIES {
                            return Err(FlowError("code"));
                        }
                    }
                    let usable: Vec<&str> =
                        offered.iter().filter_map(|f| factor_word(*f)).collect();
                    let current = req
                        .factor
                        .as_ref()
                        .map(|f| f.0)
                        .filter(|f| offered.contains(f));
                    let factor = match current {
                        Some(f) => f,
                        None => match usable.as_slice() {
                            [] => return Err(FlowError("unsupported_2fa")),
                            [one] => factor_from(one),
                            many => factor_from(&io.choose("factor", many).await?),
                        },
                    };
                    if factor == Factor::Email && !again {
                        blocking(self.provider.send_email_code(&req))?;
                    }
                    let hint = match (again, factor) {
                        (true, _) => "wrong code, try again".to_string(),
                        (false, Factor::Email) => format!("sent to {mail}"),
                        (false, _) => "your authenticator app".to_string(),
                    };
                    let code = self.code(io, &req, code_kind(factor), &hint).await?;
                    req.factor = Some((factor, code));
                }
                LoginOutcome::DeviceOtp => {
                    let again = req.device_otp.is_some();
                    if again {
                        wrong += 1;
                        if wrong >= TRIES {
                            return Err(FlowError("code"));
                        }
                    }
                    let hint = if again {
                        "wrong code, try again".to_string()
                    } else {
                        format!("a new device: the code emailed to {mail}")
                    };
                    let code = self.code(io, &req, "new_device", &hint).await?;
                    req.device_otp = Some(code);
                }
            }
        }
    }
}

fn factor_from(w: &str) -> Factor {
    match w {
        "email" => Factor::Email,
        _ => Factor::Authenticator,
    }
}

impl LoginFlow for BitwardenFlow {
    fn methods(&self) -> Vec<Method> {
        vec![Method::Password]
    }

    fn run<'a>(&'a self, form: Form, io: &'a mut Io) -> BoxFuture<'a, Result<SignedIn, FlowError>> {
        Box::pin(async move {
            let password = match form.secret("password") {
                Some(p) => Secret::text(p.to_string()),
                None => Secret::text(io.secret("password", "Master password").await?),
            };
            if form.purpose == Purpose::Unlock {
                let rec = self.rec.clone().ok_or(FlowError("not_found"))?;
                io.show(Step::Checking);
                let s = blocking(self.provider.unlock(&rec, Proof::Password(&password)))?;
                *self.out.lock().unwrap() = Some((rec, s));
                return Ok(SignedIn::default());
            }
            self.login(form, io, password).await
        })
    }
}

#[cfg(test)]
mod tests;
