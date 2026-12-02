//! A vault passkey (Bitwarden's `fido2Credentials` entry) as the
//! authenticator signs with it, by Bitwarden's own rules
//! (clients `fido2-authenticator.service.ts`, `fido2-utils.ts`):
//! the counter stays 0 when it is 0 and goes up by one otherwise, the user
//! handle is `Fido2Utils.stringToArray` (base64url, standard base64
//! accepted), BE and BS are always set (synced credentials).

use spectra_vault_fido::cred::{credential_id_bytes, key_from_b64url};
use spectra_vault_fido::{Assertion, CtapError};

use crate::vault::passkey::Passkey;

/// The counter to report and store: 0 stays 0 ("not counted").
pub fn next_counter(stored: u32) -> u32 {
    if stored == 0 {
        0
    } else {
        stored.saturating_add(1)
    }
}

/// Bitwarden's userHandle to bytes; empty when absent or undecodable.
pub fn user_handle(b64: &str) -> Vec<u8> {
    use base64::Engine;
    use base64::engine::general_purpose::{
        STANDARD_NO_PAD_INDIFFERENT, URL_SAFE_NO_PAD_INDIFFERENT,
    };
    let s = b64.trim().trim_end_matches('=');
    URL_SAFE_NO_PAD_INDIFFERENT
        .decode(s)
        .or_else(|_| STANDARD_NO_PAD_INDIFFERENT.decode(s))
        .unwrap_or_default()
}

/// The credential to sign with. The caller zeroizes `pkcs8` afterwards.
pub fn assertion(p: &Passkey) -> Result<Assertion, CtapError> {
    let pkcs8 = zeroize::Zeroizing::new(key_from_b64url(p.key_value.expose())?);
    Ok(Assertion {
        pkcs8: pkcs8.to_vec(),
        cred_id: credential_id_bytes(&p.credential_id).ok_or(CtapError::Other)?,
        counter: next_counter(p.counter),
        user_handle: user_handle(&p.user_handle),
        user_name: Some(p.user_name.clone()).filter(|s| !s.is_empty()),
        display_name: Some(p.user_display_name.clone()).filter(|s| !s.is_empty()),
        discoverable: p.discoverable,
        backed_up: true,
    })
}

#[cfg(test)]
#[path = "stored_tests.rs"]
mod tests;
