//! Credentials: keys, credential ids, authenticator data, COSE keys.

pub mod auth_data;
pub mod cose;
pub mod id;
pub mod key;

pub use auth_data::{Attested, AuthData, flags, rp_id_hash};
pub use cose::CoseKey;
pub use id::{credential_id_bytes, credential_id_string, guid_string, new_credential_id};
pub use key::{Passkey, key_from_b64url, key_to_b64url, public_key, sign_assertion};
