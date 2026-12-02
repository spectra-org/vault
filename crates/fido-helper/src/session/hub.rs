//! The session table: at most one connection and one device per uid, the
//! newest connection wins. Logs uids and sizes, never report contents.

use std::collections::BTreeMap;
use std::io;
use std::os::fd::RawFd;

use super::Client;
use super::relay::{self, Reaction};
use crate::uhid::{DeviceFactory, UhidDevice};

/// Field order matters: the device is destroyed before the connection closes.
struct Session<D, C> {
    dev: D,
    conn: C,
}

/// Which side of whose session a polled fd belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Client(u32),
    Device(u32),
}

pub struct Hub<F: DeviceFactory, C: Client> {
    factory: F,
    sessions: BTreeMap<u32, Session<F::Device, C>>,
    log: fn(&str),
}

impl<F: DeviceFactory, C: Client> Hub<F, C> {
    pub fn new(factory: F, log: fn(&str)) -> Self {
        Hub {
            factory,
            sessions: BTreeMap::new(),
            log,
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.sessions.len()
    }

    #[cfg(test)]
    pub fn has(&self, uid: u32) -> bool {
        self.sessions.contains_key(&uid)
    }

    /// A new connection from `uid`: root is refused; an older session of the
    /// same uid is destroyed and closed first, then the new device is made.
    pub fn connect(&mut self, uid: u32, conn: C) {
        if uid == 0 {
            (self.log)("refused a connection from uid 0");
            return;
        }
        if self.sessions.remove(&uid).is_some() {
            (self.log)(&format!("uid {uid}: replaced by a newer connection"));
        }
        match self.factory.create(uid) {
            Ok(dev) => {
                self.sessions.insert(uid, Session { dev, conn });
                (self.log)(&format!("uid {uid}: connected, device created"));
            }
            Err(e) => (self.log)(&format!("uid {uid}: could not create the device: {e}")),
        }
    }

    pub fn disconnect(&mut self, uid: u32, why: &str) {
        if self.sessions.remove(&uid).is_some() {
            (self.log)(&format!(
                "uid {uid}: disconnected ({why}), device destroyed"
            ));
        }
    }

    /// Every fd to poll, with what it is.
    pub fn poll_set(&self) -> Vec<(RawFd, Side)> {
        let mut out = Vec::with_capacity(self.sessions.len() * 2);
        for (&uid, s) in &self.sessions {
            out.push((s.conn.fd(), Side::Client(uid)));
            out.push((s.dev.fd(), Side::Device(uid)));
        }
        out
    }

    pub fn ready(&mut self, side: Side) {
        match side {
            Side::Client(uid) => self.client_ready(uid),
            Side::Device(uid) => self.device_ready(uid),
        }
    }

    /// The connection has a datagram (or hung up).
    pub fn client_ready(&mut self, uid: u32) {
        let Some(s) = self.sessions.get_mut(&uid) else {
            return;
        };
        let data = match s.conn.recv() {
            Ok(Some(d)) => d,
            Ok(None) => return self.disconnect(uid, "closed"),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
            Err(e) => return self.disconnect(uid, &format!("read error: {e}")),
        };
        let Some(ev) = relay::on_datagram(&data) else {
            let why = format!("sent {} bytes, not 64", data.len());
            return self.disconnect(uid, &why);
        };
        if let Err(e) = s.dev.write_event(&ev) {
            self.disconnect(uid, &format!("uhid write failed: {e}"));
        }
    }

    /// The device has a kernel event.
    pub fn device_ready(&mut self, uid: u32) {
        let Some(s) = self.sessions.get_mut(&uid) else {
            return;
        };
        let ev = match s.dev.read_event() {
            Ok(ev) => ev,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
            Err(e) => return self.disconnect(uid, &format!("uhid read failed: {e}")),
        };
        match relay::on_kernel(ev) {
            Reaction::ToClient(report) => {
                if let Err(e) = s.conn.send(&report) {
                    if e.kind() == io::ErrorKind::WouldBlock {
                        (self.log)(&format!("uid {uid}: client queue full, report dropped"));
                    } else {
                        self.disconnect(uid, &format!("send failed: {e}"));
                    }
                }
            }
            Reaction::ToKernel(reply) => {
                if let Err(e) = s.dev.write_event(&reply) {
                    self.disconnect(uid, &format!("uhid write failed: {e}"));
                }
            }
            Reaction::Log(line) => (self.log)(&format!("uid {uid}: {line}")),
            Reaction::Nothing => {}
        }
    }
}
