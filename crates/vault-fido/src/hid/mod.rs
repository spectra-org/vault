//! CTAPHID: CTAP over 64-byte HID reports (CTAP 2.0 §8.1).

pub mod frame;
mod transport;
#[cfg(test)]
mod transport_tests;

pub use transport::{DEVICE_VERSION, MSG_TIMEOUT, Transport};

/// Bytes in one HID report.
pub const REPORT_LEN: usize = 64;
/// The broadcast channel, used only for INIT.
pub const BROADCAST_CID: u32 = 0xffff_ffff;

/// CTAPHID command codes (without the 0x80 init bit).
pub mod cmd {
    pub const PING: u8 = 0x01;
    pub const MSG: u8 = 0x03;
    pub const LOCK: u8 = 0x04;
    pub const INIT: u8 = 0x06;
    pub const WINK: u8 = 0x08;
    pub const CBOR: u8 = 0x10;
    pub const CANCEL: u8 = 0x11;
    pub const KEEPALIVE: u8 = 0x3b;
    pub const ERROR: u8 = 0x3f;
}

/// CTAPHID_ERROR codes.
pub mod err {
    pub const INVALID_CMD: u8 = 0x01;
    pub const INVALID_PAR: u8 = 0x02;
    pub const INVALID_LEN: u8 = 0x03;
    pub const INVALID_SEQ: u8 = 0x04;
    pub const MSG_TIMEOUT: u8 = 0x05;
    pub const CHANNEL_BUSY: u8 = 0x06;
    pub const INVALID_CHANNEL: u8 = 0x0b;
    pub const OTHER: u8 = 0x7f;
}

/// INIT capability flags.
pub mod capability {
    pub const WINK: u8 = 0x01;
    pub const CBOR: u8 = 0x04;
    /// Does not implement CTAPHID_MSG (CTAP1/U2F).
    pub const NMSG: u8 = 0x08;
}

/// The kind of a complete message handed to the caller, and of a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    /// CTAPHID_CBOR: a CTAP2 request (`ctap2::Request::parse`).
    Cbor,
    /// CTAPHID_MSG: a CTAP1/U2F APDU. The transport answers these itself
    /// (0x6D00), so they never reach the caller; kept for `respond`.
    Msg,
}

impl Cmd {
    pub fn code(self) -> u8 {
        match self {
            Cmd::Cbor => cmd::CBOR,
            Cmd::Msg => cmd::MSG,
        }
    }
}

/// What the transport wants done after a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// Write this report back to the host.
    Send([u8; REPORT_LEN]),
    /// A complete request for the authenticator. Answer it with
    /// `Transport::respond` (and keepalives while waiting on the user).
    Request {
        cid: u32,
        cmd: Cmd,
        payload: Vec<u8>,
    },
    /// The host cancelled the pending request on `cid` (CTAPHID_CANCEL, or an
    /// INIT on that channel). Stop prompting and answer
    /// `CtapError::KeepaliveCancel` (a reply after an INIT resync is dropped).
    Cancel { cid: u32 },
}

/// CTAPHID_KEEPALIVE status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum KeepaliveStatus {
    /// Still working.
    Processing = 1,
    /// Waiting for the user (presence or verification).
    UpNeeded = 2,
}
