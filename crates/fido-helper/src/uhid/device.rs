//! Adapter: a real uhid device. Each open of /dev/uhid is one device; it
//! lives until UHID_DESTROY or the fd closes.

use std::ffi::CString;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

use super::descriptor::device_for;
use super::event::{self, EVENT_SIZE, KernelEvent};
use super::{DeviceFactory, UhidDevice};

pub struct KernelDevice {
    fd: OwnedFd,
}

impl KernelDevice {
    pub fn open(path: &str, uid: u32) -> io::Result<Self> {
        let c = CString::new(path).map_err(|_| io::ErrorKind::InvalidInput)?;
        // SAFETY: a valid NUL-terminated path; the fd is owned right away.
        let raw = unsafe {
            libc::open(
                c.as_ptr(),
                libc::O_RDWR | libc::O_CLOEXEC | libc::O_NONBLOCK,
            )
        };
        if raw < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is a fresh fd nobody else owns.
        let mut dev = KernelDevice {
            fd: unsafe { OwnedFd::from_raw_fd(raw) },
        };
        dev.write_event(&event::create2(&device_for(uid)))?;
        Ok(dev)
    }
}

impl UhidDevice for KernelDevice {
    fn fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    fn read_event(&mut self) -> io::Result<KernelEvent> {
        let mut buf = vec![0u8; EVENT_SIZE];
        // SAFETY: the buffer is EVENT_SIZE bytes long.
        let n = unsafe { libc::read(self.fd(), buf.as_mut_ptr().cast(), buf.len()) };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        event::decode(&buf[..n as usize]).ok_or_else(|| io::Error::other("short uhid event"))
    }

    fn write_event(&mut self, ev: &[u8]) -> io::Result<()> {
        // SAFETY: `ev` is a valid buffer of ev.len() bytes.
        let n = unsafe { libc::write(self.fd(), ev.as_ptr().cast(), ev.len()) };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        if n as usize != ev.len() {
            return Err(io::Error::other("short uhid write"));
        }
        Ok(())
    }
}

impl Drop for KernelDevice {
    fn drop(&mut self) {
        // Closing alone destroys it too; say so explicitly first.
        let _ = self.write_event(&event::destroy());
    }
}

/// Opens /dev/uhid (or a given path) per user.
pub struct KernelFactory {
    pub path: String,
}

impl DeviceFactory for KernelFactory {
    type Device = KernelDevice;

    fn create(&mut self, uid: u32) -> io::Result<KernelDevice> {
        KernelDevice::open(&self.path, uid)
    }
}
