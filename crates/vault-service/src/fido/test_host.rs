//! Tests only: a fake spectra-fido-helper (a seqpacket listener in a temp
//! dir) and the host side of CTAPHID (what a browser would send), blocking.

use std::os::fd::{AsFd, OwnedFd};
use std::path::Path;
use std::time::Duration;

use ciborium::value::Value;
use rustix::net::{
    AddressFamily, RecvFlags, SendFlags, SocketAddrUnix, SocketFlags, SocketType, sockopt,
};
use spectra_vault_fido::cbor;
use spectra_vault_fido::hid::{BROADCAST_CID, cmd, frame};

/// Listens like the helper; `accept` gives the "kernel" end.
pub fn listen(path: &Path) -> OwnedFd {
    let fd = rustix::net::socket_with(
        AddressFamily::UNIX,
        SocketType::SEQPACKET,
        SocketFlags::CLOEXEC,
        None,
    )
    .unwrap();
    rustix::net::bind(&fd, &SocketAddrUnix::new(path).unwrap()).unwrap();
    rustix::net::listen(&fd, 4).unwrap();
    fd
}

pub struct Host {
    fd: OwnedFd,
    pub cid: u32,
}

impl Host {
    /// Accepts the service's connection and opens a channel (INIT).
    pub fn accept(listener: &OwnedFd) -> Host {
        let fd = rustix::net::accept(listener).unwrap();
        sockopt::set_socket_timeout(&fd, sockopt::Timeout::Recv, Some(Duration::from_secs(20)))
            .unwrap();
        let mut h = Host {
            fd,
            cid: BROADCAST_CID,
        };
        let nonce = [7u8; 8];
        let (c, r) = h.exchange(cmd::INIT, &nonce);
        assert_eq!(c, cmd::INIT);
        assert_eq!(&r[..8], &nonce);
        h.cid = u32::from_be_bytes([r[8], r[9], r[10], r[11]]);
        h
    }

    pub fn send_raw(&self, command: u8, payload: &[u8]) {
        for r in frame::fragment(self.cid, command, payload) {
            rustix::net::send(self.fd.as_fd(), &r, SendFlags::empty()).unwrap();
        }
    }

    fn recv(&self) -> [u8; 64] {
        let mut r = [0u8; 64];
        let (n, _) = rustix::net::recv(self.fd.as_fd(), &mut r[..], RecvFlags::empty())
            .expect("a report within 20 s");
        assert_eq!(n, 64);
        r
    }

    /// The next whole message (keepalives skipped; counted in `keepalives`).
    pub fn receive(&self, keepalives: &mut usize) -> (u8, Vec<u8>) {
        loop {
            let r = self.recv();
            let frame::Packet::Init {
                cid,
                cmd: c,
                len,
                data,
            } = frame::parse(&r)
            else {
                continue;
            };
            assert_eq!(cid, self.cid);
            if c == cmd::KEEPALIVE {
                *keepalives += 1;
                continue;
            }
            let mut buf = data.to_vec();
            while buf.len() < len {
                let r = self.recv();
                if let frame::Packet::Cont { data, .. } = frame::parse(&r) {
                    buf.extend_from_slice(data);
                }
            }
            buf.truncate(len);
            return (c, buf);
        }
    }

    pub fn exchange(&self, command: u8, payload: &[u8]) -> (u8, Vec<u8>) {
        self.send_raw(command, payload);
        self.receive(&mut 0)
    }

    /// A CTAP2 request; the reply's status byte and the rest.
    pub fn ctap(&self, command: u8, params: Option<Value>) -> (u8, Vec<u8>, usize) {
        let mut p = vec![command];
        if let Some(v) = params {
            p.extend(cbor::encode(&v));
        }
        self.send_raw(cmd::CBOR, &p);
        let mut ka = 0;
        let (c, r) = self.receive(&mut ka);
        assert_eq!(c, cmd::CBOR);
        (r[0], r[1..].to_vec(), ka)
    }
}
