//! Which browser a `browser` client belongs to: the socket peer is
//! `spectra-browser-host`, which the browser starts as its own child, so
//! the browser is the peer's parent (`/proc/<pid>/stat`, the ppid only).
//! The peer's word is never taken for it.

use std::os::fd::AsFd;

/// The parent pid of the socket's peer; None when it can't be told.
pub fn browser_pid(s: &impl AsFd) -> Option<u32> {
    let c = rustix::net::sockopt::socket_peercred(s.as_fd()).ok()?;
    let stat = std::fs::read_to_string(format!("/proc/{}/stat", c.pid.as_raw_nonzero())).ok()?;
    parent(&stat)
}

/// The ppid field of a `/proc/<pid>/stat` line (after the `comm` in
/// parentheses, which may itself hold spaces and parentheses).
pub fn parent(stat: &str) -> Option<u32> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let mut f = rest.split_whitespace();
    let _state = f.next()?;
    f.next()?.parse().ok().filter(|p| *p > 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_lines() {
        assert_eq!(
            parent("4242 (spectra-browser-host) S 4100 4242 4100 0 -1"),
            Some(4100)
        );
        assert_eq!(parent("7 (a) b) (c) R 99 7 7"), Some(99), "a comm with ')'");
        assert_eq!(parent("7 (orphan) S 1 7 7"), None, "reparented to init");
        assert_eq!(parent("garbage"), None);
    }

    #[test]
    fn own_socket_pair_is_this_process() {
        let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
        let me = std::fs::read_to_string("/proc/self/stat").unwrap();
        assert_eq!(browser_pid(&a), parent(&me));
    }
}
