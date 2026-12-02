use std::time::{Duration, Instant};

use super::frame::fragment;
use super::*;

const NONCE: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

fn sends(out: &[Out]) -> Vec<[u8; 64]> {
    out.iter()
        .filter_map(|o| match o {
            Out::Send(r) => Some(*r),
            _ => None,
        })
        .collect()
}

fn error_code(out: &[Out]) -> Option<u8> {
    let s = sends(out);
    (s.len() == 1 && s[0][4] == 0xbf).then(|| s[0][7])
}

fn open(t: &mut Transport, now: Instant) -> u32 {
    let out = t.report(&fragment(BROADCAST_CID, cmd::INIT, &NONCE)[0], now);
    let r = sends(&out)[0];
    u32::from_be_bytes([r[15], r[16], r[17], r[18]])
}

fn send(t: &mut Transport, cid: u32, c: u8, payload: &[u8], now: Instant) -> Vec<Out> {
    fragment(cid, c, payload)
        .iter()
        .flat_map(|r| t.report(r, now))
        .collect()
}

#[test]
fn init_reply_layout() {
    let mut t = Transport::new();
    let out = t.report(
        &fragment(BROADCAST_CID, cmd::INIT, &NONCE)[0],
        Instant::now(),
    );
    let r = sends(&out);
    assert_eq!(r.len(), 1);
    // CID ffffffff, CMD 0x86, BCNT 17, nonce, new CID 1, proto 2, 0.1.0, caps 0x0c.
    let expected: [u8; 24] = [
        0xff, 0xff, 0xff, 0xff, 0x86, 0x00, 0x11, 1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 1, 2, 0, 1, 0,
        0x0c,
    ];
    assert_eq!(&r[0][..24], &expected);
    assert!(r[0][24..].iter().all(|&b| b == 0));
}

#[test]
fn channels_are_distinct_and_unknown_ones_refused() {
    let mut t = Transport::new();
    let now = Instant::now();
    let a = open(&mut t, now);
    let b = open(&mut t, now);
    assert_ne!(a, b);
    assert_eq!(
        error_code(&send(&mut t, 0x1234, cmd::PING, &[1], now)),
        Some(err::INVALID_CHANNEL)
    );
    assert_eq!(
        error_code(&send(&mut t, BROADCAST_CID, cmd::PING, &[1], now)),
        Some(err::INVALID_CHANNEL)
    );
    assert_eq!(
        error_code(&send(&mut t, 0, cmd::INIT, &NONCE, now)),
        Some(err::INVALID_CHANNEL)
    );
    assert_eq!(
        error_code(&send(&mut t, BROADCAST_CID, cmd::INIT, &[1; 4], now)),
        Some(err::INVALID_LEN)
    );
}

#[test]
fn ping_echoes_long_payloads() {
    let mut t = Transport::new();
    let now = Instant::now();
    let cid = open(&mut t, now);
    let payload: Vec<u8> = (0..150u8).collect();
    let r = sends(&send(&mut t, cid, cmd::PING, &payload, now));
    assert_eq!(r, fragment(cid, cmd::PING, &payload));
}

#[test]
fn wink_lock_msg() {
    let mut t = Transport::new();
    let now = Instant::now();
    let cid = open(&mut t, now);
    assert_eq!(
        sends(&send(&mut t, cid, cmd::WINK, &[], now)),
        fragment(cid, cmd::WINK, &[])
    );
    assert_eq!(
        error_code(&send(&mut t, cid, cmd::LOCK, &[5], now)),
        Some(err::INVALID_CMD)
    );
    let r = sends(&send(&mut t, cid, cmd::MSG, &[0, 3, 0, 0, 0], now));
    assert_eq!(r, fragment(cid, cmd::MSG, &[0x6d, 0x00]));
}

#[test]
fn cbor_request_respond_and_busy() {
    let mut t = Transport::new();
    let now = Instant::now();
    let a = open(&mut t, now);
    let b = open(&mut t, now);
    let payload: Vec<u8> = vec![0x01; 100];
    let out = send(&mut t, a, cmd::CBOR, &payload, now);
    assert_eq!(
        out,
        vec![Out::Request {
            cid: a,
            cmd: Cmd::Cbor,
            payload: payload.clone()
        }]
    );
    assert_eq!(t.pending(), Some(a));
    assert_eq!(
        error_code(&send(&mut t, b, cmd::CBOR, &[4], now)),
        Some(err::CHANNEL_BUSY)
    );
    assert_eq!(
        error_code(&send(&mut t, a, cmd::PING, &[4], now)),
        Some(err::CHANNEL_BUSY)
    );
    assert!(t.respond(b, Cmd::Cbor, &[0]).is_empty());
    assert_eq!(
        t.respond(a, Cmd::Cbor, &[0, 0xa0]),
        fragment(a, cmd::CBOR, &[0, 0xa0])
    );
    assert_eq!(t.pending(), None);
    assert_eq!(
        error_code(&send(&mut t, a, cmd::CBOR, &[], now)),
        Some(err::INVALID_LEN)
    );
}

#[test]
fn busy_while_another_channel_assembles() {
    let mut t = Transport::new();
    let now = Instant::now();
    let a = open(&mut t, now);
    let b = open(&mut t, now);
    let frames = fragment(a, cmd::CBOR, &[7; 100]);
    assert!(t.report(&frames[0], now).is_empty());
    assert_eq!(
        error_code(&send(&mut t, b, cmd::PING, &[1], now)),
        Some(err::CHANNEL_BUSY)
    );
    // A stray continuation from b is ignored; a's message still completes.
    let mut stray = frames[1];
    stray[..4].copy_from_slice(&b.to_be_bytes());
    assert!(t.report(&stray, now).is_empty());
    let out = t.report(&frames[1], now);
    assert!(matches!(&out[..], [Out::Request { cid, .. }] if *cid == a));
}

#[test]
fn bad_sequence_aborts() {
    let mut t = Transport::new();
    let now = Instant::now();
    let cid = open(&mut t, now);
    let frames = fragment(cid, cmd::CBOR, &[7; 200]);
    t.report(&frames[0], now);
    assert_eq!(
        error_code(&t.report(&frames[2], now)),
        Some(err::INVALID_SEQ)
    );
    assert!(
        t.report(&frames[1], now).is_empty(),
        "nothing assembling any more"
    );
}

#[test]
fn missing_continuation_times_out() {
    let mut t = Transport::new();
    let now = Instant::now();
    let cid = open(&mut t, now);
    let frames = fragment(cid, cmd::CBOR, &[7; 100]);
    t.report(&frames[0], now);
    assert!(t.tick(now + Duration::from_millis(2900)).is_empty());
    let out = t.tick(now + MSG_TIMEOUT);
    assert_eq!(out, vec![Out::Send(frame::error(cid, err::MSG_TIMEOUT))]);
    assert!(t.report(&frames[1], now + MSG_TIMEOUT).is_empty());
}

#[test]
fn too_long_is_invalid_len() {
    let mut t = Transport::new();
    let now = Instant::now();
    let cid = open(&mut t, now);
    let mut r = fragment(cid, cmd::CBOR, &[1])[0];
    r[5..7].copy_from_slice(&7610u16.to_be_bytes());
    assert_eq!(error_code(&t.report(&r, now)), Some(err::INVALID_LEN));
}

#[test]
fn cancel_marks_the_pending_request() {
    let mut t = Transport::new();
    let now = Instant::now();
    let cid = open(&mut t, now);
    send(&mut t, cid, cmd::CBOR, &[2, 0xa0], now);
    assert!(!t.cancelled(cid));
    let out = send(&mut t, cid, cmd::CANCEL, &[], now);
    assert_eq!(out, vec![Out::Cancel { cid }]);
    assert!(t.cancelled(cid));
    assert!(send(&mut t, cid, cmd::CANCEL, &[], now).is_empty(), "once");
    assert_eq!(t.respond(cid, Cmd::Cbor, &[0x2d]).len(), 1);
    assert!(!t.cancelled(cid));
}

#[test]
fn init_on_a_channel_resyncs_it() {
    let mut t = Transport::new();
    let now = Instant::now();
    let cid = open(&mut t, now);
    send(&mut t, cid, cmd::CBOR, &[2, 0xa0], now);
    let out = send(&mut t, cid, cmd::INIT, &NONCE, now);
    assert_eq!(out[0], Out::Cancel { cid });
    let r = sends(&out)[0];
    assert_eq!(
        &r[..5],
        &[
            cid.to_be_bytes()[0],
            cid.to_be_bytes()[1],
            cid.to_be_bytes()[2],
            cid.to_be_bytes()[3],
            0x86
        ]
    );
    assert_eq!(u32::from_be_bytes([r[15], r[16], r[17], r[18]]), cid);
    assert_eq!(t.pending(), None);
    assert!(
        t.respond(cid, Cmd::Cbor, &[0]).is_empty(),
        "late reply dropped"
    );
}

#[test]
fn keepalive_report() {
    let t = Transport::new();
    let k = t.keepalive(5, KeepaliveStatus::UpNeeded);
    assert_eq!(&k[..8], &[0, 0, 0, 5, 0xbb, 0, 1, 2]);
}
