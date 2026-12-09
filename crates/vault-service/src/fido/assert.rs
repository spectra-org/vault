//! authenticatorGetAssertion (105 phase 3): find the vault's passkeys for
//! the RP (unlocking a locked account first when none is open that has
//! one), let the user pick in the passkey sheet (PK1), sign. Silent
//! requests (`up` false) never prompt.

use spectra_vault_core::config::Verify;
use spectra_vault_core::protocol::Method;
use spectra_vault_core::sheet::{Finger, FingerState, PasskeyChoice, Sheet};
use spectra_vault_fido::ctap2::GetAssertion;
use spectra_vault_fido::{Authenticator, CtapError};

use super::ask::Ask;
use super::pin::PinRef;
use super::{debug, stored};
use crate::fingerprint::flow::Run;
use crate::vault::passkeys::Candidate;

const TRIES: usize = 5;

fn choice(c: &Candidate) -> PasskeyChoice {
    PasskeyChoice {
        id: c.choice_id(),
        account: c.account.clone(),
        item: c.item_name.clone(),
        user: c.passkey.user_name.clone(),
        display: c.passkey.user_display_name.clone(),
    }
}

/// The reply bytes for `req`.
pub async fn run(ask: &mut Ask, req: GetAssertion, pin: &PinRef) -> Vec<u8> {
    match flow(ask, &req, pin).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("vault: passkeys: sign-in for {} refused ({e})", req.rp_id);
            e.reply()
        }
    }
}

async fn flow(ask: &mut Ask, req: &GetAssertion, pin: &PinRef) -> Result<Vec<u8>, CtapError> {
    let checked = Authenticator::check_get_assertion(req, |proto, auth| {
        pin.lock()
            .unwrap()
            .verify(proto, &req.client_data_hash, auth)
            .is_ok()
    });
    if let Err(r) = checked {
        return Err(r.error);
    }
    let rp = req.rp_id.clone();
    let find = |ask: &Ask| {
        ask.core
            .vault
            .lock()
            .unwrap()
            .passkeys_for(&rp, &req.allow_list)
    };
    let mut found = find(ask);
    let dbg = debug::on(ask.core.cfg().passkeys.debug);
    if dbg {
        eprintln!("{}", debug::request(req, found.len()));
    }
    if !req.up {
        // Silent (a host probing which credential exists): no prompt.
        let c = found.into_iter().next().ok_or(CtapError::NoCredentials)?;
        return sign(ask, req, &c, false, dbg);
    }
    if found.is_empty() {
        let (_, locked) = ask.core.vault.lock().unwrap().open_and_locked();
        for account in locked {
            ask.unlock(&account, &format!("{rp} needs a passkey"))
                .await?;
            found = find(ask);
            if !found.is_empty() {
                break;
            }
        }
        // The RP named its credentials and none is ours: say so at once
        // (CTAP 2.0 §5.2), no empty sheet. Clients that try a list of
        // credentials one by one (teams-for-linux) only go on to the next
        // one on NO_CREDENTIALS; a dismissed empty sheet ended their loop.
        if found.is_empty() && !req.allow_list.is_empty() {
            return Err(CtapError::NoCredentials);
        }
    }
    if dbg {
        // Several for one RP (a stale one from an earlier registration):
        // usernameless lets the user pick one the RP no longer knows.
        let ids: Vec<(&str, &str)> = found
            .iter()
            .map(|c| (c.passkey.credential_id.as_str(), c.account.as_str()))
            .collect();
        eprintln!("{}", debug::candidates(&ids));
    }
    let verify = ask.core.cfg().passkeys.verify == Verify::Always;
    // A finger verifies for the accounts whose key is held (an interactive
    // unlock came first; decision 171).
    let fingers = if verify {
        let names: Vec<String> = found.iter().map(|c| c.account.clone()).collect();
        ask.core.finger_accounts(&names)
    } else {
        Vec::new()
    };
    let mut finger = (!fingers.is_empty()).then(|| {
        let held = ask.core.fingers.lock().unwrap();
        Finger {
            state: FingerState::Waiting,
            tries_left: fingers
                .iter()
                .map(|a| held.tries_left(a))
                .min()
                .unwrap_or(0),
            ..Default::default()
        }
    });
    let mut reader = finger.is_some().then(|| Run::start(&ask.core.deps.reader));
    let mut matched = false;
    let choices: Vec<PasskeyChoice> = found.iter().map(choice).collect();
    let mut error = String::new();
    for _ in 0..TRIES {
        let err = std::mem::take(&mut error);
        let show = |f: &Option<Finger>| Sheet::Passkey {
            rp: rp.clone(),
            choices: choices.clone(),
            verify: verify && !found.is_empty(),
            error: err.clone(),
            finger: f.clone(),
        };
        let a = ask
            .sheet_finger(&show, &mut reader, &fingers, &mut finger, &mut matched)
            .await?;
        if found.is_empty() {
            return Err(CtapError::NoCredentials);
        }
        if !a.ok {
            return Err(CtapError::OperationDenied);
        }
        let c = match found.iter().find(|c| c.choice_id() == a.choice) {
            Some(c) => c,
            None if found.len() == 1 && a.choice.is_empty() => &found[0],
            None => {
                error = "pick a passkey".into();
                continue;
            }
        };
        if verify && a.method == Method::Fingerprint {
            // Only on the service's own match, for an account it may verify.
            if !(matched && fingers.contains(&c.account)) {
                error = format!("use the PIN or password for {}", c.account);
                continue;
            }
        } else if verify && !ask.verified(&c.account, &a).await {
            error = "wrong PIN or password".into();
            continue;
        }
        drop(reader.take());
        let reply = sign(ask, req, c, true, dbg)?;
        eprintln!("vault: passkeys: signed in to {rp}");
        return Ok(reply);
    }
    Err(CtapError::OperationDenied)
}

fn sign(
    ask: &Ask,
    req: &GetAssertion,
    c: &Candidate,
    uv: bool,
    dbg: bool,
) -> Result<Vec<u8>, CtapError> {
    let p = &c.passkey;
    let mut assertion = stored::assertion(p)?;
    let counter = assertion.counter;
    let reply = Authenticator::get_assertion(req, Some(&assertion), uv);
    zeroize::Zeroize::zeroize(&mut assertion.pkcs8);
    let reply = reply?;
    if dbg {
        eprintln!("{}", debug::reply(&p.credential_id, &c.account, &reply));
    }
    if counter > 0 && req.up {
        let mut p = p.duplicate();
        p.counter = counter;
        let (core, account, item) = (ask.core.clone(), c.account.clone(), c.item.clone());
        spectra_rt::spawn(async move {
            if let Err(e) = super::save::save(&core, &account, Some(item), p, false).await {
                eprintln!("vault: passkeys: counter not saved ({e:#})");
            }
        });
    }
    Ok(reply)
}
