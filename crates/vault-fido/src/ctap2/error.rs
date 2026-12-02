//! CTAP status codes (CTAP 2.0 §6.3). The first byte of every CTAP2 reply.

/// A CTAP1/CTAP2 status code other than success. `code()` is the wire byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum CtapError {
    InvalidCommand = 0x01,
    InvalidParameter = 0x02,
    InvalidLength = 0x03,
    InvalidSeq = 0x04,
    Timeout = 0x05,
    ChannelBusy = 0x06,
    CborUnexpectedType = 0x11,
    InvalidCbor = 0x12,
    MissingParameter = 0x14,
    LimitExceeded = 0x15,
    CredentialExcluded = 0x19,
    Processing = 0x21,
    InvalidCredential = 0x22,
    UserActionPending = 0x23,
    OperationPending = 0x24,
    NoOperations = 0x25,
    UnsupportedAlgorithm = 0x26,
    OperationDenied = 0x27,
    KeyStoreFull = 0x28,
    UnsupportedOption = 0x2B,
    InvalidOption = 0x2C,
    KeepaliveCancel = 0x2D,
    NoCredentials = 0x2E,
    UserActionTimeout = 0x2F,
    NotAllowed = 0x30,
    PinInvalid = 0x31,
    PinBlocked = 0x32,
    PinAuthInvalid = 0x33,
    PinAuthBlocked = 0x34,
    PinNotSet = 0x35,
    PinRequired = 0x36,
    PinPolicyViolation = 0x37,
    PinTokenExpired = 0x38,
    RequestTooLarge = 0x39,
    ActionTimeout = 0x3A,
    UpRequired = 0x3B,
    UvBlocked = 0x3C,
    InvalidSubcommand = 0x3E,
    Other = 0x7F,
}

impl CtapError {
    /// The status byte on the wire.
    pub fn code(self) -> u8 {
        self as u8
    }

    /// The whole reply for this error: just the status byte.
    pub fn reply(self) -> Vec<u8> {
        vec![self.code()]
    }
}

impl std::fmt::Display for CtapError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CTAP error {:?} (0x{:02x})", self, self.code())
    }
}

impl std::error::Error for CtapError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_the_spec() {
        assert_eq!(CtapError::InvalidCommand.code(), 0x01);
        assert_eq!(CtapError::CredentialExcluded.code(), 0x19);
        assert_eq!(CtapError::UnsupportedAlgorithm.code(), 0x26);
        assert_eq!(CtapError::OperationDenied.code(), 0x27);
        assert_eq!(CtapError::KeepaliveCancel.code(), 0x2D);
        assert_eq!(CtapError::NoCredentials.code(), 0x2E);
        assert_eq!(CtapError::NotAllowed.code(), 0x30);
        assert_eq!(CtapError::PinNotSet.code(), 0x35);
        assert_eq!(CtapError::Other.reply(), vec![0x7F]);
    }
}
