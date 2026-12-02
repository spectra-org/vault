//! The Bitwarden sign-in's steps on a scripted provider: master password,
//! a second factor (one, or a choice; a wrong code asked again), the
//! emailed code with `send`, the new-device code, unlock.

use std::sync::Mutex;
use std::time::Duration;

use anyhow::bail;
use spectra_accounts::flow::run::start;

use super::*;
use crate::vault::item::Item;

struct NoSession;
impl Session for NoSession {
    fn items(&self, _: &str) -> anyhow::Result<Vec<Item>> {
        Ok(Vec::new())
    }
    fn sync(&mut self, _: &mut AccountRecord) -> anyhow::Result<String> {
        Ok("[]".into())
    }
    fn user_key(&self) -> Secret {
        Secret::text("k".to_string())
    }
    fn wrap_pin(&self, _: &AccountRecord, _: &Secret) -> anyhow::Result<String> {
        Ok(String::new())
    }
}

/// A server: the password `pw`, then `factors` (a code `123456`; a wrong
/// one an error, as Vaultwarden), or the new-device code `777`.
#[derive(Default)]
struct Script {
    factors: Vec<Factor>,
    device: bool,
    emails: Mutex<usize>,
    seen: Mutex<Vec<String>>,
}

impl VaultProvider for Script {
    fn login(&self, r: &LoginRequest) -> anyhow::Result<LoginOutcome> {
        self.seen.lock().unwrap().push(format!(
            "{:?}/{:?}",
            r.factor.as_ref().map(|f| (f.0, f.1.clone())),
            r.device_otp
        ));
        if r.password.expose() != "pw" {
            bail!("login: Username or password is incorrect. Try again (400)");
        }
        if !self.factors.is_empty() {
            match &r.factor {
                None => return Ok(LoginOutcome::SecondFactor(self.factors.clone())),
                Some((_, c)) if c != "123456" => bail!("login: Invalid TOTP code (400)"),
                _ => {}
            }
        }
        if self.device && r.device_otp.as_deref() != Some("777") {
            return Ok(LoginOutcome::DeviceOtp);
        }
        Ok(LoginOutcome::Done(
            Box::new(AccountRecord {
                name: r.name.clone(),
                server: r.server.clone(),
                email: r.email.clone(),
                device_id: r.device_id.clone(),
                ..Default::default()
            }),
            Box::new(NoSession),
        ))
    }
    fn send_email_code(&self, _: &LoginRequest) -> anyhow::Result<()> {
        *self.emails.lock().unwrap() += 1;
        Ok(())
    }
    fn unlock(&self, rec: &AccountRecord, p: Proof) -> anyhow::Result<Box<dyn Session>> {
        match p {
            Proof::Password(s) if s.expose() == "pw" && rec.name == "a" => Ok(Box::new(NoSession)),
            _ => bail!("wrong master password"),
        }
    }
}

fn form(pw: Option<&str>) -> Form {
    let mut f = Form {
        kind: "bitwarden".into(),
        name: "work".into(),
        ..Default::default()
    };
    f.fields.insert("url".into(), "bitwarden.eu".into());
    f.fields.insert("email".into(), "Me@X.org".into());
    if let Some(p) = pw {
        f.secrets.insert("password".into(), p.into());
    }
    f
}

/// Runs the flow, answering each step; the outcome, the steps, the slot.
fn drive(
    p: Arc<Script>,
    f: Form,
    rec: Option<AccountRecord>,
    answer: impl Fn(&Step, usize) -> Option<Input> + Send + 'static,
) -> (Result<SignedIn, FlowError>, Vec<Step>, Slot) {
    let out: Slot = Arc::default();
    let flow = Arc::new(BitwardenFlow {
        provider: p,
        device_id: "dev".into(),
        rec,
        out: out.clone(),
    });
    let (tx, rx) = std::sync::mpsc::channel();
    let (stx, srx) = std::sync::mpsc::channel::<Step>();
    let run = start(
        flow,
        f,
        1,
        move |_, s| {
            let _ = stx.send(s);
        },
        move |_, r| {
            let _ = tx.send(r);
        },
    );
    let mut steps = Vec::new();
    loop {
        if let Ok(s) = srx.recv_timeout(Duration::from_millis(20)) {
            let n = steps
                .iter()
                .filter(|x| matches!(x, Step::Code { .. }))
                .count();
            if let Some(i) = answer(&s, n) {
                run.answer(i);
            }
            steps.push(s);
            continue;
        }
        if let Ok(r) = rx.try_recv() {
            while let Ok(s) = srx.try_recv() {
                steps.push(s);
            }
            return (r, steps, out);
        }
    }
}

fn codes(steps: &[Step]) -> Vec<(String, String)> {
    steps
        .iter()
        .filter_map(|s| match s {
            Step::Code { kind, hint } => Some((kind.clone(), hint.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn password_only_signs_in_and_hands_the_keys_over() {
    let p = Arc::new(Script::default());
    let (r, _, out) = drive(p, form(Some("pw")), None, |_, _| None);
    assert_eq!(r.unwrap().server.as_deref(), Some("vault.bitwarden.eu"));
    let (rec, _) = out.lock().unwrap().take().unwrap();
    assert_eq!(rec.server, "https://vault.bitwarden.eu");
    assert_eq!(rec.email, "me@x.org");
    assert_eq!(rec.device_id, "dev");
}

#[test]
fn the_master_password_is_asked_when_missing_and_a_wrong_one_fails() {
    let p = Arc::new(Script::default());
    let (r, steps, _) = drive(p.clone(), form(None), None, |s, _| match s {
        Step::Secret { field, .. } => Some(Input::Secret {
            field: field.clone(),
            value: "nope".into(),
        }),
        _ => None,
    });
    assert_eq!(r.unwrap_err(), FlowError("auth"));
    assert!(matches!(&steps[0], Step::Secret { label, .. } if label == "Master password"));
}

#[test]
fn an_authenticator_code_wrong_then_right() {
    let p = Arc::new(Script {
        factors: vec![Factor::Authenticator],
        ..Default::default()
    });
    let (r, steps, out) = drive(p.clone(), form(Some("pw")), None, |s, n| match s {
        Step::Code { .. } => Some(Input::Code(if n == 0 { "000000" } else { "123456" }.into())),
        _ => None,
    });
    r.unwrap();
    assert!(out.lock().unwrap().is_some());
    let c = codes(&steps);
    assert_eq!(c[0], ("totp".into(), "your authenticator app".into()));
    assert_eq!(c[1].1, "wrong code, try again");
    assert_eq!(*p.emails.lock().unwrap(), 0);
}

#[test]
fn several_factors_ask_which_and_email_sends_and_resends() {
    let p = Arc::new(Script {
        factors: vec![Factor::Authenticator, Factor::Email, Factor::Other(7)],
        ..Default::default()
    });
    let (r, steps, _) = drive(p.clone(), form(Some("pw")), None, |s, _| match s {
        Step::Choose { options, .. } => {
            assert_eq!(options, &["authenticator", "email"]);
            Some(Input::Choose("email".into()))
        }
        Step::Code { hint, .. } if hint.starts_with("sent to") => {
            Some(Input::Choose("send".into()))
        }
        Step::Code { .. } => Some(Input::Code("123456".into())),
        _ => None,
    });
    r.unwrap();
    let c = codes(&steps);
    assert_eq!(c[0], ("email".into(), "sent to me@x.org".into()));
    assert_eq!(c[1].1, "sent again to me@x.org");
    assert_eq!(*p.emails.lock().unwrap(), 2);
}

#[test]
fn the_new_device_code() {
    let p = Arc::new(Script {
        device: true,
        ..Default::default()
    });
    let (r, steps, _) = drive(p.clone(), form(Some("pw")), None, |s, _| match s {
        Step::Code { .. } => Some(Input::Code(" 777 ".into())),
        _ => None,
    });
    r.unwrap();
    assert_eq!(codes(&steps)[0].0, "new_device");
    assert!(
        p.seen
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .ends_with("Some(\"777\")")
    );
}

#[test]
fn unsupported_factors_and_cancel() {
    let p = Arc::new(Script {
        factors: vec![Factor::Yubikey],
        ..Default::default()
    });
    let (r, _, _) = drive(p, form(Some("pw")), None, |_, _| None);
    assert_eq!(r.unwrap_err(), FlowError("unsupported_2fa"));
    let p = Arc::new(Script {
        factors: vec![Factor::Authenticator],
        ..Default::default()
    });
    let (r, _, out) = drive(p, form(Some("pw")), None, |s, _| {
        matches!(s, Step::Code { .. }).then_some(Input::Cancel)
    });
    assert_eq!(r.unwrap_err(), FlowError::CANCELLED);
    assert!(out.lock().unwrap().is_none());
}

#[test]
fn unlock_is_local_and_asks_only_the_password() {
    let p = Arc::new(Script::default());
    let mut f = form(Some("pw"));
    f.purpose = Purpose::Unlock;
    let rec = AccountRecord {
        name: "a".into(),
        ..Default::default()
    };
    let (r, _, out) = drive(p.clone(), f, Some(rec), |_, _| None);
    r.unwrap();
    assert!(out.lock().unwrap().is_some());
    assert!(p.seen.lock().unwrap().is_empty(), "no server round trip");
}

#[test]
fn kinds_never_carry_text() {
    for (m, k) in [
        (
            "login: Username or password is incorrect. Try again (400)",
            "auth",
        ),
        (
            "server: https only (http only to localhost): http://x",
            "bad_url",
        ),
        ("login: Invalid TOTP code (400)", "code"),
        ("prelogin: io: Connection refused", "network"),
        ("login: whatever (500)", "server"),
    ] {
        assert_eq!(kind_of(&anyhow::anyhow!("{m}")), k, "{m}");
    }
}
