//! The authenticator's own rules and reply building, so the service only
//! prompts the user and stores credentials.

use crate::cred::{
    Attested, AuthData, Passkey, flags, new_credential_id, public_key, rp_id_hash, sign_assertion,
};
use crate::ctap2::response::{self, AAGUID, AssertionUser};
use crate::ctap2::{CtapError, GetAssertion, MakeCredential, Request};

/// A refused request: the error, and whether the spec wants user presence
/// before it is sent (the excluded-credential and PIN probe cases), so a host
/// cannot learn which credentials exist without the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refusal {
    pub error: CtapError,
    pub after_presence: bool,
}

impl Refusal {
    fn now(error: CtapError) -> Self {
        Refusal {
            error,
            after_presence: false,
        }
    }
    fn after_presence(error: CtapError) -> Self {
        Refusal {
            error,
            after_presence: true,
        }
    }
}

/// The key and id for a credential being made. The caller stores `pkcs8`,
/// `cred_id`, the RP, the user and `discoverable = req.rk` once the reply is
/// sent.
#[derive(Debug, Clone)]
pub struct NewCred {
    pub pkcs8: Vec<u8>,
    pub cred_id: Vec<u8>,
    /// The sign counter to report (the caller's policy; Bitwarden-style synced
    /// passkeys keep 0).
    pub counter: u32,
    /// Sets BE|BS: a synced passkey (Bitwarden marks its passkeys so).
    pub backed_up: bool,
}

impl NewCred {
    /// A fresh P-256 key with a random v4 GUID as its id, counter 0.
    pub fn generate(backed_up: bool) -> Self {
        let (pkcs8, _) = Passkey::generate();
        NewCred {
            pkcs8,
            cred_id: new_credential_id().to_vec(),
            counter: 0,
            backed_up,
        }
    }
}

/// The stored credential chosen for an assertion.
#[derive(Debug, Clone)]
pub struct Assertion {
    pub pkcs8: Vec<u8>,
    pub cred_id: Vec<u8>,
    /// The sign counter to report, already advanced if the caller counts.
    pub counter: u32,
    pub user_handle: Vec<u8>,
    pub user_name: Option<String>,
    pub display_name: Option<String>,
    pub discoverable: bool,
    pub backed_up: bool,
}

/// Stateless; the functions are grouped here for discoverability.
pub struct Authenticator;

impl Authenticator {
    /// The reply for requests that need neither the user nor credentials:
    /// getInfo, reset, getNextAssertion. `None` for makeCredential,
    /// getAssertion, clientPIN, credential management and selection (selection: answer
    /// `ctap2::response::empty_ok()` after user presence, `OperationDenied`
    /// if the user declines).
    pub fn immediate(req: &Request) -> Option<Vec<u8>> {
        Some(match req {
            Request::GetInfo => response::get_info(),
            // The vault owns the credentials; a host must not wipe them.
            Request::Reset => CtapError::OperationDenied.reply(),
            // We never report numberOfCredentials > 1.
            Request::GetNextAssertion => CtapError::NotAllowed.reply(),
            // clientPIN and credential management need the PIN session and
            // the vault (`crate::pin`), so the caller answers them.
            Request::MakeCredential(_)
            | Request::GetAssertion(_)
            | Request::Selection
            | Request::ClientPin(_)
            | Request::CredentialManagement(_) => {
                return None;
            }
        })
    }

    /// Checks before prompting: the PIN probe, the excludeList (via
    /// `is_excluded`, which says whether the caller holds a credential with
    /// that id for `req.rp.id`), the algorithm, pinAuth (via `pin_ok`:
    /// protocol and pinAuth over the clientDataHash checked against the
    /// caller's PIN token). `Ok(true)`: verified by the PIN token.
    pub fn check_make_credential(
        req: &MakeCredential,
        is_excluded: impl Fn(&[u8]) -> bool,
        pin_ok: impl Fn(Option<i64>, &[u8]) -> bool,
    ) -> Result<bool, Refusal> {
        if req.is_selection_probe() {
            return Err(Refusal::after_presence(CtapError::PinInvalid));
        }
        if req.exclude_list.iter().any(|id| is_excluded(id)) {
            return Err(Refusal::after_presence(CtapError::CredentialExcluded));
        }
        if !req.wants_es256() {
            return Err(Refusal::now(CtapError::UnsupportedAlgorithm));
        }
        pin_check(req.pin_protocol, req.pin_auth.as_deref(), pin_ok)
    }

    /// Checks before prompting for getAssertion: the PIN probe and pinAuth
    /// (as for makeCredential).
    pub fn check_get_assertion(
        req: &GetAssertion,
        pin_ok: impl Fn(Option<i64>, &[u8]) -> bool,
    ) -> Result<bool, Refusal> {
        if req.pin_auth.as_deref() == Some(&[]) {
            return Err(Refusal::after_presence(CtapError::PinInvalid));
        }
        pin_check(req.pin_protocol, req.pin_auth.as_deref(), pin_ok)
    }

    /// The makeCredential reply for a credential the user approved. `uv`:
    /// the user was verified (not just present).
    pub fn make_credential(
        req: &MakeCredential,
        cred: &NewCred,
        uv: bool,
    ) -> Result<Vec<u8>, CtapError> {
        if !req.wants_es256() {
            return Err(CtapError::UnsupportedAlgorithm);
        }
        let auth = AuthData {
            rp_id_hash: rp_id_hash(&req.rp.id),
            flags: flags::UP | uv_flag(uv) | backup_flags(cred.backed_up),
            sign_count: cred.counter,
            attested: Some(Attested {
                aaguid: AAGUID,
                cred_id: cred.cred_id.clone(),
                public_key: public_key(&cred.pkcs8)?,
            }),
        };
        let auth = auth.to_bytes();
        let sig = sign_assertion(&cred.pkcs8, &auth, &req.client_data_hash)?;
        Ok(response::make_credential(&auth, &sig))
    }

    /// The getAssertion reply. `chosen`: the credential the user picked (or
    /// the only match), `None` when the caller has no credential for
    /// `req.rp_id` that `req.allows` (→ `NoCredentials`). With `req.up`
    /// false the caller must not prompt and the UP flag stays clear.
    pub fn get_assertion(
        req: &GetAssertion,
        chosen: Option<&Assertion>,
        uv: bool,
    ) -> Result<Vec<u8>, CtapError> {
        let c = chosen.ok_or(CtapError::NoCredentials)?;
        if !req.allows(&c.cred_id) || (req.allow_list.is_empty() && !c.discoverable) {
            return Err(CtapError::NoCredentials);
        }
        let up = if req.up { flags::UP } else { 0 };
        let auth = AuthData {
            rp_id_hash: rp_id_hash(&req.rp_id),
            flags: up | uv_flag(uv) | backup_flags(c.backed_up),
            sign_count: c.counter,
            attested: None,
        }
        .to_bytes();
        let signature = sign_assertion(&c.pkcs8, &auth, &req.client_data_hash)?;
        // The user handle whenever it is known, as Bitwarden's authenticator
        // returns it (CTAP 2.0 §5.2 requires it for discoverable credentials
        // and allows it otherwise; RPs such as Entra look the user up by it).
        // Names only after user verification, without an allowList, and only
        // for discoverable credentials.
        let identify = uv && req.allow_list.is_empty() && c.discoverable;
        let user = (!c.user_handle.is_empty()).then(|| AssertionUser {
            id: &c.user_handle,
            name: c.user_name.as_deref().filter(|_| identify),
            display_name: c.display_name.as_deref().filter(|_| identify),
        });
        Ok(response::get_assertion(&c.cred_id, &auth, &signature, user))
    }
}

fn pin_check(
    protocol: Option<i64>,
    pin_auth: Option<&[u8]>,
    pin_ok: impl Fn(Option<i64>, &[u8]) -> bool,
) -> Result<bool, Refusal> {
    match pin_auth {
        None => Ok(false),
        Some(a) if pin_ok(protocol, a) => Ok(true),
        Some(_) => Err(Refusal::now(CtapError::PinAuthInvalid)),
    }
}

fn uv_flag(uv: bool) -> u8 {
    if uv { flags::UV } else { 0 }
}

fn backup_flags(backed_up: bool) -> u8 {
    if backed_up { flags::BE | flags::BS } else { 0 }
}

#[cfg(test)]
#[path = "authenticator_tests.rs"]
mod tests;
