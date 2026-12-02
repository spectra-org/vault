//! Test-only client for spectra-fido-helper (the VM check in
//! nix/tests/vault-fido-helper.nix): connects and answers CTAPHID INIT, PING
//! and authenticatorGetInfo with a fixed minimal map. Never a real key.
//!
//! fake_key [--socket <path>]          serve until the helper hangs up
//! fake_key --expect-close [--socket]  exit 0 if the helper closes at once

use std::mem;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

const INIT: u8 = 0x86;
const PING: u8 = 0x81;
const CBOR: u8 = 0x90;
const CANCEL: u8 = 0x91;
const ERROR: u8 = 0xbf;
const NEW_CID: [u8; 4] = [0x5f, 0xd0, 0x00, 0x01];
const AAGUID: [u8; 16] = *b"spectra-fake-key";

fn connect(path: &str) -> OwnedFd {
    let mut addr: libc::sockaddr_un = unsafe { mem::zeroed() };
    addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (d, s) in addr.sun_path.iter_mut().zip(path.as_bytes()) {
        *d = *s as libc::c_char;
    }
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, 0) };
    assert!(fd >= 0, "socket: {}", std::io::Error::last_os_error());
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let len = mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
    let rc = unsafe {
        libc::connect(
            fd.as_raw_fd(),
            (&addr as *const libc::sockaddr_un).cast(),
            len,
        )
    };
    if rc != 0 {
        eprintln!(
            "fake_key: connect {path}: {}",
            std::io::Error::last_os_error()
        );
        std::process::exit(3);
    }
    fd
}

fn recv(fd: &OwnedFd, timeout_ms: i32) -> Option<Vec<u8>> {
    let mut p = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    if unsafe { libc::poll(&mut p, 1, timeout_ms) } <= 0 {
        return Some(vec![]); // timeout: nothing yet
    }
    let mut buf = [0u8; 128];
    let n = unsafe { libc::recv(fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) };
    (n > 0).then(|| buf[..n as usize].to_vec())
}

fn send(fd: &OwnedFd, cid: &[u8], cmd: u8, data: &[u8]) {
    assert!(data.len() <= 57, "single-packet replies only");
    let mut pkt = [0u8; 64];
    pkt[..4].copy_from_slice(cid);
    pkt[4] = cmd;
    pkt[5] = (data.len() >> 8) as u8;
    pkt[6] = data.len() as u8;
    pkt[7..7 + data.len()].copy_from_slice(data);
    let n = unsafe { libc::send(fd.as_raw_fd(), pkt.as_ptr().cast(), 64, libc::MSG_NOSIGNAL) };
    assert_eq!(n, 64, "send: {}", std::io::Error::last_os_error());
}

fn get_info() -> Vec<u8> {
    // status 0, then {1: ["FIDO_2_0"], 3: h'<aaguid>'}
    let mut v = vec![0x00, 0xa2, 0x01, 0x81, 0x68];
    v.extend(b"FIDO_2_0");
    v.extend([0x03, 0x50]);
    v.extend(AAGUID);
    v
}

fn answer(fd: &OwnedFd, pkt: &[u8]) {
    let (cid, cmd) = (&pkt[..4], pkt[4]);
    if cmd & 0x80 == 0 {
        return; // continuation packet: requests here are single-packet
    }
    let len = ((pkt[5] as usize) << 8 | pkt[6] as usize).min(57);
    let data = &pkt[7..7 + len];
    eprintln!("fake_key: cmd {cmd:#04x}, {len} bytes");
    match cmd {
        INIT if len == 8 => {
            let mut r = data.to_vec();
            r.extend(NEW_CID);
            r.extend([2, 1, 0, 0, 0x04 | 0x08]);
            // Answered on the channel it came on (the broadcast one at first).
            send(fd, cid, INIT, &r);
        }
        PING => send(fd, cid, PING, data),
        CBOR if data.first() == Some(&0x04) => send(fd, cid, CBOR, &get_info()),
        CBOR => send(fd, cid, CBOR, &[0x01]),
        CANCEL => {}
        _ => send(fd, cid, ERROR, &[0x01]),
    }
}

fn main() {
    let mut path = "/run/spectra-fido/helper.sock".to_string();
    let mut expect_close = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--socket" => path = args.next().expect("--socket needs a path"),
            "--expect-close" => expect_close = true,
            other => panic!("unknown argument {other}"),
        }
    }
    let fd = connect(&path);
    if expect_close {
        match recv(&fd, 5000) {
            None => println!("closed"),
            Some(_) => {
                println!("still open");
                std::process::exit(1);
            }
        }
        return;
    }
    println!("fake_key: connected");
    loop {
        match recv(&fd, -1) {
            None => {
                println!("fake_key: helper closed the connection");
                return;
            }
            Some(pkt) if pkt.len() == 64 => answer(&fd, &pkt),
            Some(pkt) => eprintln!("fake_key: unexpected {} bytes", pkt.len()),
        }
    }
}
