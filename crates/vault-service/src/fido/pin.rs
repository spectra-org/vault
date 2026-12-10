//! The security key's PIN and credential listing (TW1, 105): clientPIN
//! with the vault's own PIN or master password (CTAP hands over only
//! LEFT(SHA-256(PIN), 16); `Core::secret_matches` compares it with the
//! secrets that opened the vault, asking once in the unlock sheet when none
//! is known), and read-only credential management of the open accounts'
//! discoverable passkeys, so `fido2-token -L -k` and teams-for-linux's
//! usernameless sign-in find them with their user handles.

use std::sync::{Arc, Mutex};

use spectra_vault_core::model::AccountInfo;
use spectra_vault_core::sheet::Sheet;
use spectra_vault_fido::CtapError;
use spectra_vault_fido::cred::{credential_id_bytes, key_from_b64url, public_key};
use spectra_vault_fido::pin::client_pin::{self, sub as pin_sub};
use spectra_vault_fido::pin::cred_mgmt::{self, sub as cm_sub};
use spectra_vault_fido::pin::session::Pending;
use spectra_vault_fido::pin::{ClientPin, CredMgmt, RkCred, Session};

use super::ask::Ask;
use super::stored;
use crate::vault::passkeys::Candidate;

/// The PIN session of one helper connection.
pub type PinRef = Arc<Mutex<Session>>;

const REASON: &str = "Security key PIN: your vault PIN or master password";

pub async fn client_pin(ask: &mut Ask, pin: &PinRef, req: ClientPin) -> Vec<u8> {
    let r = match req.sub_command {
        pin_sub::GET_PIN_RETRIES => Ok(client_pin::retries_reply(pin.lock().unwrap().retries())),
        pin_sub::GET_KEY_AGREEMENT => pin.lock().unwrap().key_agreement(&req),
        pin_sub::GET_PIN_TOKEN | pin_sub::GET_PIN_TOKEN_WITH_PERMISSIONS => {
            token(ask, pin, &req).await
        }
        // The PIN is the vault's: set and change it there.
        pin_sub::SET_PIN | pin_sub::CHANGE_PIN => Err(CtapError::NotAllowed),
        _ => Err(CtapError::InvalidSubcommand),
    };
    r.unwrap_or_else(|e| {
        eprintln!("vault: passkeys: security key PIN step refused ({e})");
        e.reply()
    })
}

async fn token(ask: &mut Ask, pin: &PinRef, req: &ClientPin) -> Result<Vec<u8>, CtapError> {
    let (shared, hash) = pin.lock().unwrap().pin_hash(req)?;
    let mut known = ask.core.secret_matches(&hash);
    if known.is_none() {
        learn_a_secret(ask).await?;
        known = ask.core.secret_matches(&hash);
    }
    if known == Some(true) {
        eprintln!("vault: passkeys: security key PIN accepted");
        return pin.lock().unwrap().issue_token(&shared);
    }
    let e = pin.lock().unwrap().wrong_pin();
    if e == CtapError::PinAuthBlocked {
        ask.core.lock(None, "wrong security key PIN");
        pin.lock().unwrap().reset_tries();
    }
    eprintln!("vault: passkeys: wrong security key PIN");
    Err(e)
}

/// No secret of an open account is known (opened from the keyring or a
/// finger, or all locked): the unlock sheet once, so its secret becomes
/// known.
async fn learn_a_secret(ask: &mut Ask) -> Result<(), CtapError> {
    let (open, locked) = ask.core.vault.lock().unwrap().open_and_locked();
    let Some(account) = open.first().cloned() else {
        let account = locked.first().ok_or(CtapError::PinNotSet)?.clone();
        // Typed, never the finger: a finger opens it without the secret the
        // PIN is compared with (and the PIN would count as wrong).
        return ask.unlock_typed(&account, REASON).await;
    };
    let info: AccountInfo = ask
        .core
        .state
        .borrow()
        .accounts
        .iter()
        .find(|a| a.name == account)
        .cloned()
        .unwrap_or_default();
    let a = ask
        .sheet(Sheet::Unlock {
            account: account.clone(),
            email: info.email,
            server: info.server,
            pin: info.pin,
            reason: REASON.into(),
            error: String::new(),
            finger: None,
        })
        .await?;
    if !a.ok {
        return Err(CtapError::OperationDenied);
    }
    // A wrong secret here just stays unknown: the PIN then counts as wrong.
    let _ = ask.verified(&account, &a).await;
    Ok(())
}

pub fn cred_mgmt(ask: &Ask, pin: &PinRef, req: CredMgmt) -> Vec<u8> {
    cred_mgmt_inner(ask, pin, &req).unwrap_or_else(|e| e.reply())
}

fn cred_mgmt_inner(ask: &Ask, pin: &PinRef, req: &CredMgmt) -> Result<Vec<u8>, CtapError> {
    let mut s = pin.lock().unwrap();
    if req.needs_auth() {
        let auth = req.pin_auth.as_deref().ok_or(CtapError::PinRequired)?;
        s.verify(req.protocol, &req.auth_message(), auth)?;
    }
    match req.sub_command {
        cm_sub::GET_CREDS_METADATA => Ok(cred_mgmt::metadata_reply(listed(ask).len())),
        cm_sub::ENUMERATE_RPS_BEGIN => {
            let mut rps = cred_mgmt::rp_ids(&listed(ask));
            if rps.is_empty() {
                return Err(CtapError::NoCredentials);
            }
            let first = rps.remove(0);
            let reply = cred_mgmt::rp_reply(&first, Some(rps.len() + 1));
            s.pending = Pending::Rps(rps);
            Ok(reply)
        }
        cm_sub::ENUMERATE_RPS_NEXT => match &mut s.pending {
            Pending::Rps(rps) if !rps.is_empty() => Ok(cred_mgmt::rp_reply(&rps.remove(0), None)),
            _ => Err(CtapError::NotAllowed),
        },
        cm_sub::ENUMERATE_CREDENTIALS_BEGIN => {
            let mut creds = cred_mgmt::for_rp_hash(&listed(ask), &req.rp_id_hash()?);
            if creds.is_empty() {
                return Err(CtapError::NoCredentials);
            }
            let first = creds.remove(0);
            let reply = cred_mgmt::cred_reply(&first, Some(creds.len() + 1));
            s.pending = Pending::Creds(creds);
            Ok(reply)
        }
        cm_sub::ENUMERATE_CREDENTIALS_NEXT => match &mut s.pending {
            Pending::Creds(c) if !c.is_empty() => Ok(cred_mgmt::cred_reply(&c.remove(0), None)),
            _ => Err(CtapError::NotAllowed),
        },
        // The vault owns its passkeys: change them there.
        cm_sub::DELETE_CREDENTIAL | cm_sub::UPDATE_USER_INFORMATION => {
            Err(CtapError::OperationDenied)
        }
        _ => Err(CtapError::InvalidSubcommand),
    }
}

/// The open accounts' discoverable passkeys as listed (ones whose key or
/// id does not parse are left out).
fn listed(ask: &Ask) -> Vec<RkCred> {
    let found = ask.core.vault.lock().unwrap().discoverable_passkeys();
    found.iter().filter_map(rk).collect()
}

fn rk(c: &Candidate) -> Option<RkCred> {
    let p = &c.passkey;
    let der = zeroize::Zeroizing::new(key_from_b64url(p.key_value.expose()).ok()?);
    Some(RkCred {
        rp_id: p.rp_id.clone(),
        cred_id: credential_id_bytes(&p.credential_id)?,
        user_id: stored::user_handle(&p.user_handle),
        user_name: Some(p.user_name.clone()).filter(|s| !s.is_empty()),
        display_name: Some(p.user_display_name.clone()).filter(|s| !s.is_empty()),
        public_key: public_key(&der).ok()?,
    })
}
