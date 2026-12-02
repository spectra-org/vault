//! `spectra-vault-fido`: the protocol side of a FIDO2 authenticator (105
//! passkeys), for the vault service to put behind a virtual USB key
//! (`/dev/uhid`). Pure: no I/O, no async runtime, no Bitwarden code, no UI.
//!
//! # Pieces
//! - [`hid`]: CTAPHID over 64-byte reports. [`hid::Transport`] assembles
//!   messages, owns channels, answers INIT/PING/WINK/MSG/LOCK itself and hands
//!   out complete CTAP2 requests as [`hid::Out::Request`].
//! - [`ctap2`]: [`ctap2::Request::parse`] for the CBOR payload, typed requests
//!   ([`ctap2::MakeCredential`], [`ctap2::GetAssertion`]), status codes
//!   ([`ctap2::CtapError`]), reply builders ([`ctap2::response`]) and our
//!   [`ctap2::AAGUID`].
//! - [`cred`]: authenticator data, COSE keys, P-256 keys (PKCS#8 DER, as
//!   Bitwarden's base64url `keyValue`), ES256 signing, credential ids as
//!   Bitwarden stores them (GUID string or `b64.` prefix).
//! - [`Authenticator`]: the authenticator's own checks and the reply bytes for
//!   a request plus the caller's decision.
//!
//! # The caller's loop
//! 1. Read a report from the uhid device, `transport.report(&r, Instant::now())`;
//!    write every `Out::Send` back. Call `transport.tick(now)` every ~100 ms.
//! 2. On `Out::Request { cid, payload, .. }`: `Request::parse(&payload)`; an
//!    error goes back as `transport.respond(cid, Cmd::Cbor, &err.reply())`.
//!    `Authenticator::immediate(&req)` answers getInfo, clientPIN, reset and
//!    getNextAssertion.
//! 3. makeCredential / getAssertion: run `check_make_credential` /
//!    `check_get_assertion` first; a [`Refusal`] with `after_presence` is sent
//!    only after the user confirmed presence. Then ask the user (presence and
//!    verification: this authenticator claims built-in UV, so it must really
//!    verify, e.g. a PIN or fingerprint in the shell) and, while waiting, send
//!    `transport.keepalive(cid, KeepaliveStatus::UpNeeded)` about every 100 ms.
//!    Watch for `Out::Cancel { cid }` (or `transport.cancelled(cid)`): stop
//!    asking and reply `CtapError::KeepaliveCancel`. The user declining is
//!    `CtapError::OperationDenied`. getAssertion with `req.up == false` is
//!    silent: no prompt.
//! 4. Build the reply with `Authenticator::make_credential` (a
//!    [`NewCred::generate`]d key; store pkcs8, credential id, RP, user and
//!    `discoverable = req.rk` once sent) or `Authenticator::get_assertion` (the
//!    stored credential the user picked, filtered by `req.allows`), and send it
//!    with `transport.respond`.
//!
//! Credential storage and the sign counter are the caller's: Bitwarden-style
//! synced passkeys keep the counter at 0 and set `backed_up` (BE|BS).
//! One credential per assertion (numberOfCredentials is never sent), so the
//! user picks among several in the caller's UI.

pub mod authenticator;
pub mod cbor;
pub mod cred;
pub mod ctap2;
pub mod hid;
pub mod pin;

pub use authenticator::{Assertion, Authenticator, NewCred, Refusal};
pub use ctap2::{CtapError, Request};
