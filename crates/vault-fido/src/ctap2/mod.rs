//! CTAP2 messages (CTAP 2.0 §5, §6): the command byte plus CBOR parameters.

mod entity;
mod error;
mod get_assertion;
mod make_credential;
pub mod response;

pub use entity::{RpEntity, UserEntity};
pub use error::CtapError;
pub use get_assertion::GetAssertion;
pub use make_credential::{ES256, MakeCredential};
pub use response::{AAGUID, MAX_MSG_SIZE};

use crate::cbor;

/// Command bytes.
pub mod command {
    pub const MAKE_CREDENTIAL: u8 = 0x01;
    pub const GET_ASSERTION: u8 = 0x02;
    pub const GET_INFO: u8 = 0x04;
    pub const CLIENT_PIN: u8 = 0x06;
    pub const RESET: u8 = 0x07;
    pub const GET_NEXT_ASSERTION: u8 = 0x08;
    pub const CREDENTIAL_MANAGEMENT: u8 = 0x0A;
    pub const SELECTION: u8 = 0x0B;
    /// credentialManagement as CTAP 2.1 PRE named it.
    pub const CREDENTIAL_MANAGEMENT_PRE: u8 = 0x41;
}

/// A parsed CTAP2 request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    MakeCredential(MakeCredential),
    GetAssertion(GetAssertion),
    GetInfo,
    /// authenticatorClientPIN.
    ClientPin(crate::pin::ClientPin),
    /// authenticatorCredentialManagement (either command byte).
    CredentialManagement(crate::pin::CredMgmt),
    Reset,
    GetNextAssertion,
    /// authenticatorSelection (CTAP 2.1): the platform asks the user to
    /// touch the key they want; answer OK after user presence.
    Selection,
}

impl Request {
    /// Parses a CTAPHID_CBOR payload. Empty: `InvalidLength`; unknown command:
    /// `InvalidCommand`; bad CBOR: `InvalidCbor`.
    pub fn parse(payload: &[u8]) -> Result<Self, CtapError> {
        let (&cmd, params) = payload.split_first().ok_or(CtapError::InvalidLength)?;
        let params = || {
            if params.is_empty() {
                Err(CtapError::MissingParameter)
            } else {
                cbor::decode(params)
            }
        };
        Ok(match cmd {
            command::MAKE_CREDENTIAL => Request::MakeCredential(MakeCredential::parse(&params()?)?),
            command::GET_ASSERTION => Request::GetAssertion(GetAssertion::parse(&params()?)?),
            command::GET_INFO => Request::GetInfo,
            command::CLIENT_PIN => Request::ClientPin(crate::pin::ClientPin::parse(&params()?)?),
            command::CREDENTIAL_MANAGEMENT | command::CREDENTIAL_MANAGEMENT_PRE => {
                Request::CredentialManagement(crate::pin::CredMgmt::parse(&params()?)?)
            }
            command::RESET => Request::Reset,
            command::GET_NEXT_ASSERTION => Request::GetNextAssertion,
            command::SELECTION => Request::Selection,
            _ => return Err(CtapError::InvalidCommand),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cbor::{encode, int};
    use ciborium::value::Value;

    #[test]
    fn simple_commands() {
        assert_eq!(Request::parse(&[0x04]), Ok(Request::GetInfo));
        assert_eq!(Request::parse(&[0x07]), Ok(Request::Reset));
        assert_eq!(Request::parse(&[0x08]), Ok(Request::GetNextAssertion));
        assert_eq!(Request::parse(&[0x0B]), Ok(Request::Selection));
        assert_eq!(Request::parse(&[0x40]), Err(CtapError::InvalidCommand));
        assert_eq!(Request::parse(&[]), Err(CtapError::InvalidLength));
    }

    #[test]
    fn client_pin_sub_command() {
        let mut p = vec![0x06];
        p.extend(encode(&Value::Map(vec![
            (int(1), int(1)),
            (int(2), int(1)),
        ])));
        let Ok(Request::ClientPin(c)) = Request::parse(&p) else {
            panic!("clientPIN")
        };
        assert_eq!((c.sub_command, c.protocol), (1, Some(1)));
        let mut cm = vec![0x41];
        cm.extend(encode(&Value::Map(vec![(int(1), int(1))])));
        assert!(matches!(
            Request::parse(&cm),
            Ok(Request::CredentialManagement(_))
        ));
        assert_eq!(Request::parse(&[0x06]), Err(CtapError::MissingParameter));
    }

    #[test]
    fn bad_cbor() {
        assert_eq!(Request::parse(&[0x01, 0xff]), Err(CtapError::InvalidCbor));
        assert_eq!(Request::parse(&[0x02]), Err(CtapError::MissingParameter));
    }
}
