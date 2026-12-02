//! The CTAPHID state machine: channels, message assembly, one request at a
//! time (CTAP 2.0 §8.1.5–8.1.9).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::frame::{self, INIT_DATA, MAX_PAYLOAD, Packet};
use super::{BROADCAST_CID, Cmd, KeepaliveStatus, Out, REPORT_LEN, capability, cmd, err};

/// Missing continuation packets for this long: ERR_MSG_TIMEOUT.
pub const MSG_TIMEOUT: Duration = Duration::from_secs(3);
/// Device version in the INIT reply (major, minor, build).
pub const DEVICE_VERSION: [u8; 3] = [0, 1, 0];
/// Channels remembered; the oldest is forgotten beyond this.
const MAX_CHANNELS: usize = 64;

struct Assembly {
    cid: u32,
    cmd: u8,
    len: usize,
    buf: Vec<u8>,
    next_seq: u8,
    deadline: Instant,
}

struct Pending {
    cid: u32,
    cancelled: bool,
}

/// One virtual device's CTAPHID side. Feed it every report the host writes
/// (`report`), call `tick` now and then for timeouts, answer requests with
/// `respond`, and send `keepalive`s while the user decides.
pub struct Transport {
    next_cid: u32,
    channels: VecDeque<u32>,
    assembly: Option<Assembly>,
    pending: Option<Pending>,
}

impl Default for Transport {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport {
    pub fn new() -> Self {
        Transport {
            next_cid: 1,
            channels: VecDeque::new(),
            assembly: None,
            pending: None,
        }
    }

    /// Handles one report from the host.
    pub fn report(&mut self, r: &[u8; REPORT_LEN], now: Instant) -> Vec<Out> {
        let mut out = self.tick(now);
        match frame::parse(r) {
            Packet::Init {
                cid,
                cmd,
                len,
                data,
            } => self.init_packet(cid, cmd, len, data, now, &mut out),
            Packet::Cont { cid, seq, data } => self.cont_packet(cid, seq, data, &mut out),
        }
        out
    }

    /// Times out a message whose continuation packets stopped coming.
    pub fn tick(&mut self, now: Instant) -> Vec<Out> {
        match &self.assembly {
            Some(a) if now >= a.deadline => {
                let cid = a.cid;
                self.assembly = None;
                vec![Out::Send(frame::error(cid, err::MSG_TIMEOUT))]
            }
            _ => Vec::new(),
        }
    }

    /// The reports answering the pending request on `cid`. Empty when no
    /// request is pending there (e.g. the host resynced the channel).
    pub fn respond(&mut self, cid: u32, kind: Cmd, payload: &[u8]) -> Vec<[u8; REPORT_LEN]> {
        match &self.pending {
            Some(p) if p.cid == cid => {
                self.pending = None;
                frame::fragment(cid, kind.code(), payload)
            }
            _ => Vec::new(),
        }
    }

    /// A CTAPHID_KEEPALIVE report; send one about every 100 ms while a
    /// request waits on the user.
    pub fn keepalive(&self, cid: u32, status: KeepaliveStatus) -> [u8; REPORT_LEN] {
        frame::fragment(cid, cmd::KEEPALIVE, &[status as u8])[0]
    }

    /// Whether the host cancelled the pending request on `cid`.
    pub fn cancelled(&self, cid: u32) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|p| p.cid == cid && p.cancelled)
    }

    /// The channel with a request handed out and not yet answered.
    pub fn pending(&self) -> Option<u32> {
        self.pending.as_ref().map(|p| p.cid)
    }

    fn known(&self, cid: u32) -> bool {
        self.channels.contains(&cid)
    }

    fn init_packet(
        &mut self,
        cid: u32,
        c: u8,
        len: usize,
        data: &[u8],
        now: Instant,
        out: &mut Vec<Out>,
    ) {
        let send = |out: &mut Vec<Out>, code| out.push(Out::Send(frame::error(cid, code)));
        if c == cmd::INIT {
            return self.init(cid, len, data, out);
        }
        if cid == 0 || cid == BROADCAST_CID || !self.known(cid) {
            return send(out, err::INVALID_CHANNEL);
        }
        if c == cmd::CANCEL {
            if let Some(p) = self
                .pending
                .as_mut()
                .filter(|p| p.cid == cid && !p.cancelled)
            {
                p.cancelled = true;
                out.push(Out::Cancel { cid });
            }
            if self.assembly.as_ref().is_some_and(|a| a.cid == cid) {
                self.assembly = None;
            }
            return;
        }
        if let Some(a) = &self.assembly {
            if a.cid == cid {
                self.assembly = None;
                return send(out, err::INVALID_SEQ);
            }
            return send(out, err::CHANNEL_BUSY);
        }
        if self.pending.is_some() {
            return send(out, err::CHANNEL_BUSY);
        }
        if len > MAX_PAYLOAD {
            return send(out, err::INVALID_LEN);
        }
        if len <= INIT_DATA {
            return self.dispatch(cid, c, data[..len].to_vec(), out);
        }
        let mut buf = Vec::with_capacity(len);
        buf.extend_from_slice(data);
        self.assembly = Some(Assembly {
            cid,
            cmd: c,
            len,
            buf,
            next_seq: 0,
            deadline: now + MSG_TIMEOUT,
        });
    }

    fn cont_packet(&mut self, cid: u32, seq: u8, data: &[u8], out: &mut Vec<Out>) {
        let Some(a) = self.assembly.as_mut().filter(|a| a.cid == cid) else {
            return; // a stray continuation: ignored (§8.1.5.3)
        };
        if seq != a.next_seq {
            self.assembly = None;
            return out.push(Out::Send(frame::error(cid, err::INVALID_SEQ)));
        }
        a.next_seq += 1;
        let take = (a.len - a.buf.len()).min(data.len());
        a.buf.extend_from_slice(&data[..take]);
        if a.buf.len() == a.len {
            let a = self.assembly.take().expect("checked above");
            self.dispatch(a.cid, a.cmd, a.buf, out);
        }
    }

    fn init(&mut self, cid: u32, len: usize, data: &[u8], out: &mut Vec<Out>) {
        if cid == 0 || (cid != BROADCAST_CID && !self.known(cid)) {
            return out.push(Out::Send(frame::error(cid, err::INVALID_CHANNEL)));
        }
        if len != 8 {
            return out.push(Out::Send(frame::error(cid, err::INVALID_LEN)));
        }
        let new_cid = if cid == BROADCAST_CID {
            self.allocate()
        } else {
            // Resync: abort what this channel had going.
            if self.assembly.as_ref().is_some_and(|a| a.cid == cid) {
                self.assembly = None;
            }
            if self.pending.as_ref().is_some_and(|p| p.cid == cid) {
                self.pending = None;
                out.push(Out::Cancel { cid });
            }
            cid
        };
        let mut reply = data[..8].to_vec();
        reply.extend_from_slice(&new_cid.to_be_bytes());
        reply.push(2); // CTAPHID protocol version
        reply.extend_from_slice(&DEVICE_VERSION);
        reply.push(capability::CBOR | capability::NMSG);
        out.extend(
            frame::fragment(cid, cmd::INIT, &reply)
                .into_iter()
                .map(Out::Send),
        );
    }

    fn allocate(&mut self) -> u32 {
        let cid = self.next_cid;
        self.next_cid = match self.next_cid.wrapping_add(1) {
            0 | BROADCAST_CID => 1,
            n => n,
        };
        if self.channels.len() == MAX_CHANNELS {
            self.channels.pop_front();
        }
        self.channels.push_back(cid);
        cid
    }

    fn dispatch(&mut self, cid: u32, c: u8, payload: Vec<u8>, out: &mut Vec<Out>) {
        let reply = |out: &mut Vec<Out>, code, data: &[u8]| {
            out.extend(frame::fragment(cid, code, data).into_iter().map(Out::Send));
        };
        match c {
            cmd::PING => reply(out, cmd::PING, &payload),
            cmd::WINK => reply(out, cmd::WINK, &[]),
            // CTAP1/U2F: "instruction not supported", so hosts use CTAP2.
            cmd::MSG => reply(out, cmd::MSG, &[0x6d, 0x00]),
            cmd::CBOR if payload.is_empty() => {
                out.push(Out::Send(frame::error(cid, err::INVALID_LEN)))
            }
            cmd::CBOR => {
                self.pending = Some(Pending {
                    cid,
                    cancelled: false,
                });
                out.push(Out::Request {
                    cid,
                    cmd: Cmd::Cbor,
                    payload,
                });
            }
            _ => out.push(Out::Send(frame::error(cid, err::INVALID_CMD))),
        }
    }
}
