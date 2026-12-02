//! CTAPHID packets (CTAP 2.0 §8.1.4): 64-byte reports.
//! Init: `CID(4) | CMD|0x80 (1) | BCNTH | BCNTL | DATA(57)`;
//! continuation: `CID(4) | SEQ(1, 0..=0x7f) | DATA(59)`.

use super::{REPORT_LEN, cmd};

/// Payload bytes in an init packet.
pub const INIT_DATA: usize = REPORT_LEN - 7;
/// Payload bytes in a continuation packet.
pub const CONT_DATA: usize = REPORT_LEN - 5;
/// The largest message: one init and 128 continuation packets (7609 bytes).
pub const MAX_PAYLOAD: usize = INIT_DATA + 128 * CONT_DATA;

/// A parsed report.
#[derive(Debug, PartialEq, Eq)]
pub enum Packet<'a> {
    Init {
        cid: u32,
        cmd: u8,
        len: usize,
        data: &'a [u8],
    },
    Cont {
        cid: u32,
        seq: u8,
        data: &'a [u8],
    },
}

pub fn parse(r: &[u8; REPORT_LEN]) -> Packet<'_> {
    let cid = u32::from_be_bytes([r[0], r[1], r[2], r[3]]);
    if r[4] & 0x80 != 0 {
        Packet::Init {
            cid,
            cmd: r[4] & 0x7f,
            len: u16::from_be_bytes([r[5], r[6]]) as usize,
            data: &r[7..],
        }
    } else {
        Packet::Cont {
            cid,
            seq: r[4],
            data: &r[5..],
        }
    }
}

/// Splits `payload` (at most `MAX_PAYLOAD` bytes; longer is cut) into
/// reports for channel `cid`, zero-padded.
pub fn fragment(cid: u32, command: u8, payload: &[u8]) -> Vec<[u8; REPORT_LEN]> {
    let payload = &payload[..payload.len().min(MAX_PAYLOAD)];
    let mut out = Vec::new();
    let mut first = [0u8; REPORT_LEN];
    first[..4].copy_from_slice(&cid.to_be_bytes());
    first[4] = command | 0x80;
    first[5..7].copy_from_slice(&(payload.len() as u16).to_be_bytes());
    let head = payload.len().min(INIT_DATA);
    first[7..7 + head].copy_from_slice(&payload[..head]);
    out.push(first);
    for (seq, chunk) in payload[head..].chunks(CONT_DATA).enumerate() {
        let mut r = [0u8; REPORT_LEN];
        r[..4].copy_from_slice(&cid.to_be_bytes());
        r[4] = seq as u8;
        r[5..5 + chunk.len()].copy_from_slice(chunk);
        out.push(r);
    }
    out
}

/// A CTAPHID_ERROR report.
pub fn error(cid: u32, code: u8) -> [u8; REPORT_LEN] {
    fragment(cid, cmd::ERROR, &[code])[0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_message_is_one_report() {
        let r = fragment(0x01020304, 0x10, &[0xaa, 0xbb]);
        assert_eq!(r.len(), 1);
        assert_eq!(&r[0][..9], &[1, 2, 3, 4, 0x90, 0, 2, 0xaa, 0xbb]);
        assert!(r[0][9..].iter().all(|&b| b == 0));
    }

    #[test]
    fn long_message_splits_with_sequence_numbers() {
        let payload: Vec<u8> = (0..200u8).collect();
        let r = fragment(7, 0x10, &payload);
        // 57 + 59 + 59 = 175 < 200 ≤ 234: four reports.
        assert_eq!(r.len(), 4);
        assert_eq!(&r[0][5..7], &[0, 200]);
        assert_eq!(r[1][4], 0);
        assert_eq!(r[3][4], 2);
        assert_eq!(r[1][5], 57);
        assert_eq!(r[3][5], 175);
        let mut back = r[0][7..].to_vec();
        for c in &r[1..] {
            back.extend_from_slice(&c[5..]);
        }
        assert_eq!(&back[..200], &payload[..]);
    }

    #[test]
    fn exact_fit_and_max() {
        assert_eq!(fragment(1, 1, &[0; INIT_DATA]).len(), 1);
        assert_eq!(fragment(1, 1, &[0; INIT_DATA + 1]).len(), 2);
        assert_eq!(MAX_PAYLOAD, 7609);
        assert_eq!(fragment(1, 1, &vec![0; MAX_PAYLOAD]).len(), 129);
    }

    #[test]
    fn parse_both_kinds() {
        let r = fragment(0xffffffff, 0x06, &[1; 8])[0];
        assert_eq!(
            parse(&r),
            Packet::Init {
                cid: 0xffffffff,
                cmd: 0x06,
                len: 8,
                data: &r[7..]
            }
        );
        let mut c = [0u8; 64];
        c[..4].copy_from_slice(&[0, 0, 0, 5]);
        c[4] = 3;
        assert_eq!(
            parse(&c),
            Packet::Cont {
                cid: 5,
                seq: 3,
                data: &c[5..]
            }
        );
    }

    #[test]
    fn error_report() {
        let e = error(9, 0x06);
        assert_eq!(&e[..8], &[0, 0, 0, 9, 0xbf, 0, 1, 0x06]);
    }
}
