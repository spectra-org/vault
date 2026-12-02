//! The unix SOCK_SEQPACKET listener: mode 0660, owned by a group, peers
//! identified by SO_PEERCRED. Adapter for the `Client` port.

use std::ffi::CString;
use std::io;
use std::mem;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

use crate::session::Client;

fn check(ret: libc::c_int) -> io::Result<libc::c_int> {
    if ret < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(ret)
    }
}

/// The gid of group `name`.
pub fn group_id(name: &str) -> io::Result<libc::gid_t> {
    let c = CString::new(name).map_err(|_| io::ErrorKind::InvalidInput)?;
    let mut grp: libc::group = unsafe { mem::zeroed() };
    let mut buf = vec![0 as libc::c_char; 16384];
    let mut out: *mut libc::group = std::ptr::null_mut();
    // SAFETY: all pointers are valid for the call; buf outlives it.
    let rc =
        unsafe { libc::getgrnam_r(c.as_ptr(), &mut grp, buf.as_mut_ptr(), buf.len(), &mut out) };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    if out.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("no group {name}"),
        ));
    }
    Ok(grp.gr_gid)
}

fn sockaddr(path: &str) -> io::Result<(libc::sockaddr_un, libc::socklen_t)> {
    // SAFETY: sockaddr_un is plain data; all zeroes is valid.
    let mut addr: libc::sockaddr_un = unsafe { mem::zeroed() };
    addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
    let bytes = path.as_bytes();
    if bytes.is_empty() || bytes.len() >= addr.sun_path.len() || bytes.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "bad socket path",
        ));
    }
    for (d, s) in addr.sun_path.iter_mut().zip(bytes) {
        *d = *s as libc::c_char;
    }
    let len = mem::size_of::<libc::sa_family_t>() + bytes.len() + 1;
    Ok((addr, len as libc::socklen_t))
}

pub struct Listener {
    fd: OwnedFd,
}

impl Listener {
    /// Binds `path` (a stale socket there is replaced), mode 0660, group `gid`.
    pub fn bind(path: &str, gid: Option<libc::gid_t>) -> io::Result<Self> {
        let (addr, len) = sockaddr(path)?;
        let flags = libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
        // SAFETY: plain syscalls on values we own.
        let fd = unsafe { OwnedFd::from_raw_fd(check(libc::socket(libc::AF_UNIX, flags, 0))?) };
        let c = CString::new(path).map_err(|_| io::ErrorKind::InvalidInput)?;
        unsafe {
            libc::unlink(c.as_ptr());
            let ptr = (&addr as *const libc::sockaddr_un).cast();
            check(libc::bind(fd.as_raw_fd(), ptr, len))?;
            check(libc::chmod(c.as_ptr(), 0o660))?;
            // Under the NixOS unit the file already has the group (it is the
            // service's gid) and chown is filtered out: only change it if not.
            if let Some(gid) = gid {
                let mut st: libc::stat = mem::zeroed();
                check(libc::stat(c.as_ptr(), &mut st))?;
                if st.st_gid != gid {
                    check(libc::chown(c.as_ptr(), u32::MAX, gid))?;
                }
            }
            check(libc::listen(fd.as_raw_fd(), 16))?;
        }
        Ok(Listener { fd })
    }

    pub fn fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    /// The next waiting connection and its peer's uid; `WouldBlock` when none.
    pub fn accept(&self) -> io::Result<(SeqConn, u32)> {
        let flags = libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
        // SAFETY: no address wanted; the new fd is owned right away.
        let raw = check(unsafe {
            libc::accept4(self.fd(), std::ptr::null_mut(), std::ptr::null_mut(), flags)
        })?;
        let conn = SeqConn {
            fd: unsafe { OwnedFd::from_raw_fd(raw) },
        };
        let uid = conn.peer_uid()?;
        Ok((conn, uid))
    }
}

/// One accepted connection.
pub struct SeqConn {
    fd: OwnedFd,
}

impl SeqConn {
    fn peer_uid(&self) -> io::Result<u32> {
        // SAFETY: ucred is plain data; getsockopt fills at most `len` bytes.
        let mut cred: libc::ucred = unsafe { mem::zeroed() };
        let mut len = mem::size_of::<libc::ucred>() as libc::socklen_t;
        check(unsafe {
            libc::getsockopt(
                self.fd.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&mut cred as *mut libc::ucred).cast(),
                &mut len,
            )
        })?;
        Ok(cred.uid)
    }
}

impl Client for SeqConn {
    fn fd(&self) -> RawFd {
        self.fd.as_raw_fd()
    }

    fn send(&mut self, report: &[u8; 64]) -> io::Result<()> {
        let flags = libc::MSG_DONTWAIT | libc::MSG_NOSIGNAL;
        // SAFETY: the report is 64 valid bytes.
        let n = unsafe { libc::send(self.fd(), report.as_ptr().cast(), report.len(), flags) };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn recv(&mut self) -> io::Result<Option<Vec<u8>>> {
        // Anything over 64 bytes is wrong anyway; MSG_TRUNC reports its real size.
        let mut buf = vec![0u8; 128];
        let flags = libc::MSG_DONTWAIT | libc::MSG_TRUNC;
        // SAFETY: buf is 128 writable bytes.
        let n = unsafe { libc::recv(self.fd(), buf.as_mut_ptr().cast(), buf.len(), flags) };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        if n == 0 {
            return Ok(None); // hang-up (an empty datagram counts as one too)
        }
        buf.resize(n as usize, 0);
        Ok(Some(buf))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_paths_are_checked() {
        assert!(sockaddr("/run/spectra-fido/helper.sock").is_ok());
        assert!(sockaddr("").is_err());
        assert!(sockaddr(&"x".repeat(200)).is_err());
    }

    #[test]
    fn peers_and_datagrams_round_trip() {
        let dir = std::env::temp_dir().join(format!("sfh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s").to_string_lossy().into_owned();
        let listener = Listener::bind(&path, None).unwrap();
        let (a, _) = sockaddr(&path).unwrap();
        let flags = libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC;
        let client = unsafe { OwnedFd::from_raw_fd(libc::socket(libc::AF_UNIX, flags, 0)) };
        let ptr = (&a as *const libc::sockaddr_un).cast();
        let len = mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
        assert_eq!(unsafe { libc::connect(client.as_raw_fd(), ptr, len) }, 0);
        let (mut conn, uid) = listener.accept().unwrap();
        assert_eq!(uid, unsafe { libc::getuid() });
        conn.send(&[5; 64]).unwrap();
        let mut got = [0u8; 100];
        let n = unsafe { libc::recv(client.as_raw_fd(), got.as_mut_ptr().cast(), 100, 0) };
        assert_eq!(n, 64);
        let big = [1u8; 100];
        unsafe { libc::send(client.as_raw_fd(), big.as_ptr().cast(), 100, 0) };
        assert_eq!(conn.recv().unwrap().unwrap().len(), 100);
        drop(client);
        assert_eq!(conn.recv().unwrap(), None);
        let mode = std::fs::metadata(&path).unwrap();
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(mode.permissions().mode() & 0o777, 0o660);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
