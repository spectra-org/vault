//! authenticatorMakeCredential (105 phase 3): the save sheet (PN1; with
//! `verify` the PIN, master password or a finger, 171) picks an
//! existing login for the RP or a new login in an open account; the new
//! key is written to the server before the reply goes out, so a site never
//! holds a passkey the vault lost.

use spectra_vault_core::config::Verify;
use spectra_vault_core::sheet::{Finger, Sheet};
use spectra_vault_fido::cred::{credential_id_string, key_to_b64url};
use spectra_vault_fido::ctap2::MakeCredential;
use spectra_vault_fido::{Authenticator, CtapError, NewCred};

use super::ask::Ask;
use super::pin::PinRef;
use crate::secret::Secret;
use crate::vault::passkey::{Passkey, now_rfc3339};

const TRIES: usize = 5;

pub async fn run(ask: &mut Ask, req: MakeCredential, pin: &PinRef) -> Vec<u8> {
    match flow(ask, &req, pin).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!(
                "vault: passkeys: new passkey for {} refused ({e})",
                req.rp.id
            );
            e.reply()
        }
    }
}

fn user_handle(id: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(id)
}

async fn flow(ask: &mut Ask, req: &MakeCredential, pin: &PinRef) -> Result<Vec<u8>, CtapError> {
    let rp = req.rp.id.clone();
    let (open, locked) = ask.core.vault.lock().unwrap().open_and_locked();
    if open.is_empty() {
        let account = locked.first().ok_or(CtapError::OperationDenied)?;
        ask.unlock(account, &format!("{rp} wants to save a passkey"))
            .await?;
    }
    let refused = {
        let v = ask.core.vault.lock().unwrap();
        let p = pin.lock().unwrap();
        Authenticator::check_make_credential(
            req,
            |id| v.holds_passkey(&rp, id),
            |proto, auth| p.verify(proto, &req.client_data_hash, auth).is_ok(),
        )
        .err()
    };
    if let Some(r) = refused {
        if r.error == CtapError::CredentialExcluded {
            // After the user saw it (CTAP: no silent probing of ids).
            let _ = ask
                .sheet(Sheet::PasskeySave {
                    rp: rp.clone(),
                    user: req.user.name.clone().unwrap_or_default(),
                    targets: Vec::new(),
                    accounts: Vec::new(),
                    verify: false,
                    error: "A passkey for this site is already in the vault".into(),
                    finger: None,
                })
                .await?;
        }
        return Err(r.error);
    }
    let (open, _) = ask.core.vault.lock().unwrap().open_and_locked();
    let targets = ask.core.vault.lock().unwrap().save_targets(&rp);
    let verify = ask.core.cfg().passkeys.verify == Verify::Always;
    // A finger verifies for the open accounts whose key is held (171).
    let mut fv = ask.core.finger_verifier(&open, verify);
    let mut error = String::new();
    for _ in 0..TRIES {
        let err = std::mem::take(&mut error);
        let show = |f: &Option<Finger>| Sheet::PasskeySave {
            rp: rp.clone(),
            user: req.user.name.clone().unwrap_or_default(),
            targets: targets.clone(),
            accounts: open.clone(),
            verify,
            error: err.clone(),
            finger: f.clone(),
        };
        let a = ask.sheet_finger(&show, &mut fv).await?;
        if !a.ok {
            return Err(CtapError::OperationDenied);
        }
        let (account, item) = match a.choice.strip_prefix("new:") {
            Some(acc) if open.iter().any(|o| o == acc) => (acc.to_string(), None),
            _ => match targets.iter().find(|t| t.id == a.choice) {
                Some(t) => {
                    let raw = t.id.split_once(':').map_or("", |x| x.1).to_string();
                    (t.account.clone(), Some(raw))
                }
                None => {
                    error = "pick a login or an account".into();
                    continue;
                }
            },
        };
        if verify && let Err(e) = ask.checked(&fv, &account, &a).await {
            error = e;
            continue;
        }
        fv.stop();
        let cred = NewCred::generate(true);
        let reply = Authenticator::make_credential(req, &cred, true)?;
        let passkey = Passkey {
            credential_id: credential_id_string(&cred.cred_id),
            rp_id: rp.clone(),
            rp_name: req.rp.name.clone().unwrap_or_default(),
            user_handle: user_handle(&req.user.id),
            user_name: req.user.name.clone().unwrap_or_default(),
            user_display_name: req.user.display_name.clone().unwrap_or_default(),
            counter: 0,
            discoverable: req.rk,
            key_value: Secret::text(key_to_b64url(&cred.pkcs8)),
            creation_date: now_rfc3339(),
        };
        let mut cred = cred;
        zeroize::Zeroize::zeroize(&mut cred.pkcs8);
        if let Err(e) = super::save::save(&ask.core, &account, item, passkey, true).await {
            eprintln!("vault: passkeys: saving for {rp} failed ({e:#})");
            return Err(CtapError::OperationDenied);
        }
        eprintln!("vault: passkeys: saved a passkey for {rp} in {account}");
        return Ok(reply);
    }
    Err(CtapError::OperationDenied)
}
