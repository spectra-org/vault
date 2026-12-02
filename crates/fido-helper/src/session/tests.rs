//! The session table with fake devices and connections.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::os::fd::RawFd;
use std::rc::Rc;

use super::Client;
use super::hub::{Hub, Side};
use crate::uhid::event::{self, KernelEvent};
use crate::uhid::{DeviceFactory, UhidDevice};

/// Everything the fakes saw, in order.
type Journal = Rc<RefCell<Vec<String>>>;

struct FakeDev {
    uid: u32,
    fd: RawFd,
    events: VecDeque<io::Result<KernelEvent>>,
    journal: Journal,
}

impl UhidDevice for FakeDev {
    fn fd(&self) -> RawFd {
        self.fd
    }
    fn read_event(&mut self) -> io::Result<KernelEvent> {
        self.events
            .pop_front()
            .unwrap_or(Err(io::ErrorKind::WouldBlock.into()))
    }
    fn write_event(&mut self, ev: &[u8]) -> io::Result<()> {
        let kind = u32::from_ne_bytes(ev[..4].try_into().unwrap());
        self.journal
            .borrow_mut()
            .push(format!("dev {} write {kind} {}", self.uid, ev[6]));
        Ok(())
    }
}

impl Drop for FakeDev {
    fn drop(&mut self) {
        self.journal
            .borrow_mut()
            .push(format!("dev {} destroyed", self.uid));
    }
}

struct Factory {
    next_fd: RawFd,
    fail: bool,
    queued: Vec<KernelEvent>,
    journal: Journal,
}

impl DeviceFactory for Factory {
    type Device = FakeDev;
    fn create(&mut self, uid: u32) -> io::Result<FakeDev> {
        if self.fail {
            return Err(io::Error::other("no uhid"));
        }
        self.next_fd += 1;
        self.journal.borrow_mut().push(format!("dev {uid} created"));
        let events = self.queued.drain(..).map(Ok).collect();
        Ok(FakeDev {
            uid,
            fd: self.next_fd,
            events,
            journal: self.journal.clone(),
        })
    }
}

struct FakeConn {
    name: &'static str,
    inbox: VecDeque<Option<Vec<u8>>>,
    journal: Journal,
}

impl Client for FakeConn {
    fn fd(&self) -> RawFd {
        100
    }
    fn send(&mut self, report: &[u8; 64]) -> io::Result<()> {
        self.journal
            .borrow_mut()
            .push(format!("{} got {}", self.name, report[0]));
        Ok(())
    }
    fn recv(&mut self) -> io::Result<Option<Vec<u8>>> {
        match self.inbox.pop_front() {
            Some(d) => Ok(d),
            None => Err(io::ErrorKind::WouldBlock.into()),
        }
    }
}

impl Drop for FakeConn {
    fn drop(&mut self) {
        self.journal
            .borrow_mut()
            .push(format!("{} closed", self.name));
    }
}

fn setup() -> (Hub<Factory, FakeConn>, Journal) {
    setup_with(false, vec![])
}

/// `fail`: device creation fails; `queued`: events the next device reports.
fn setup_with(fail: bool, queued: Vec<KernelEvent>) -> (Hub<Factory, FakeConn>, Journal) {
    let journal: Journal = Rc::default();
    let f = Factory {
        next_fd: 0,
        fail,
        queued,
        journal: journal.clone(),
    };
    (Hub::new(f, |_| {}), journal)
}

fn conn(name: &'static str, j: &Journal, inbox: Vec<Option<Vec<u8>>>) -> FakeConn {
    FakeConn {
        name,
        inbox: inbox.into(),
        journal: j.clone(),
    }
}

fn take(j: &Journal) -> Vec<String> {
    std::mem::take(&mut *j.borrow_mut())
}

#[test]
fn root_is_refused() {
    let (mut hub, j) = setup();
    hub.connect(0, conn("root", &j, vec![]));
    assert_eq!(hub.len(), 0);
    assert_eq!(take(&j), ["root closed"]);
}

#[test]
fn one_device_per_uid_newest_wins() {
    let (mut hub, j) = setup();
    hub.connect(1000, conn("a1", &j, vec![]));
    hub.connect(1000, conn("a2", &j, vec![]));
    assert_eq!(hub.len(), 1);
    // The old device goes before the old connection, both before the new device.
    assert_eq!(
        take(&j),
        [
            "dev 1000 created",
            "dev 1000 destroyed",
            "a1 closed",
            "dev 1000 created"
        ]
    );
}

#[test]
fn users_get_their_own_devices() {
    let (mut hub, j) = setup();
    hub.connect(1000, conn("alice", &j, vec![]));
    hub.connect(1001, conn("bob", &j, vec![]));
    assert_eq!(hub.len(), 2);
    assert!(hub.has(1000) && hub.has(1001));
    let sides: Vec<Side> = hub.poll_set().into_iter().map(|(_, s)| s).collect();
    assert_eq!(
        sides,
        [
            Side::Client(1000),
            Side::Device(1000),
            Side::Client(1001),
            Side::Device(1001)
        ]
    );
    take(&j);
}

#[test]
fn a_failed_device_drops_the_connection() {
    let (mut hub, j) = setup_with(true, vec![]);
    hub.connect(1000, conn("a", &j, vec![]));
    assert_eq!(hub.len(), 0);
    assert_eq!(take(&j), ["a closed"]);
}

#[test]
fn datagrams_become_input_reports() {
    let (mut hub, j) = setup();
    hub.connect(1000, conn("a", &j, vec![Some(vec![7; 64])]));
    take(&j);
    hub.ready(Side::Client(1000));
    assert_eq!(take(&j), [format!("dev 1000 write {} 7", event::INPUT2)]);
    // Nothing more to read: still connected.
    hub.ready(Side::Client(1000));
    assert!(hub.has(1000));
}

#[test]
fn a_wrong_size_closes_that_connection_only() {
    let (mut hub, j) = setup();
    hub.connect(1000, conn("a", &j, vec![Some(vec![7; 65])]));
    hub.connect(1001, conn("b", &j, vec![]));
    take(&j);
    hub.ready(Side::Client(1000));
    assert!(!hub.has(1000) && hub.has(1001));
    assert_eq!(take(&j), ["dev 1000 destroyed", "a closed"]);
}

#[test]
fn hang_up_destroys_the_device() {
    let (mut hub, j) = setup();
    hub.connect(1000, conn("a", &j, vec![None]));
    take(&j);
    hub.ready(Side::Client(1000));
    assert_eq!(hub.len(), 0);
    assert_eq!(take(&j), ["dev 1000 destroyed", "a closed"]);
}

#[test]
fn kernel_output_goes_to_the_owner() {
    let mut padded = vec![0u8];
    padded.extend([4u8; 64]);
    let (mut hub, j) = setup_with(
        false,
        vec![
            KernelEvent::Start,
            KernelEvent::Output(vec![3; 64]),
            KernelEvent::Output(padded),
            KernelEvent::Output(vec![1; 10]),
            KernelEvent::GetReport { id: 9 },
        ],
    );
    hub.connect(1000, conn("a", &j, vec![]));
    take(&j);
    for _ in 0..6 {
        hub.ready(Side::Device(1000));
    }
    assert_eq!(
        take(&j),
        [
            "a got 3".to_string(),
            "a got 4".into(),
            format!("dev 1000 write {} 0", event::GET_REPORT_REPLY)
        ]
    );
    assert!(hub.has(1000));
}

#[test]
fn events_for_gone_users_are_ignored() {
    let (mut hub, j) = setup();
    hub.ready(Side::Client(5));
    hub.ready(Side::Device(5));
    hub.disconnect(5, "test");
    assert!(take(&j).is_empty());
}
