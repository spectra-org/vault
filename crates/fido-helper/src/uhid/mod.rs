//! /dev/uhid: the event layout, the FIDO device identity, the real device
//! (adapter) and the port the session logic talks to.

pub mod descriptor;
pub mod device;
pub mod event;

use std::io;
use std::os::fd::RawFd;

use event::KernelEvent;

/// Port: one virtual HID device. Dropping it destroys the device.
pub trait UhidDevice {
    /// For poll(): readable when the kernel has an event.
    fn fd(&self) -> RawFd;
    /// The next kernel event; `WouldBlock` when there is none.
    fn read_event(&mut self) -> io::Result<KernelEvent>;
    /// Writes one encoded event (see `event`).
    fn write_event(&mut self, ev: &[u8]) -> io::Result<()>;
}

/// Port: makes the device for a user.
pub trait DeviceFactory {
    type Device: UhidDevice;
    fn create(&mut self, uid: u32) -> io::Result<Self::Device>;
}
