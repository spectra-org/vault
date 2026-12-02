//! The poll loop: the listener plus every session's connection and device.

use std::io;

use crate::session::hub::{Hub, Side};
use crate::socket::{Listener, SeqConn};
use crate::uhid::DeviceFactory;

pub fn run<F: DeviceFactory>(listener: Listener, hub: &mut Hub<F, SeqConn>) -> io::Result<()> {
    loop {
        let set = hub.poll_set();
        let mut fds: Vec<libc::pollfd> = std::iter::once(listener.fd())
            .chain(set.iter().map(|(fd, _)| *fd))
            .map(|fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        // SAFETY: fds is a valid array of fds.len() pollfds.
        let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) };
        if n < 0 {
            let e = io::Error::last_os_error();
            if e.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        // Sessions first: a reconnect accepted below may replace one of them.
        let ready: Vec<Side> = set
            .iter()
            .zip(&fds[1..])
            .filter(|(_, p)| p.revents != 0)
            .map(|((_, side), _)| *side)
            .collect();
        for side in ready {
            hub.ready(side);
        }
        if fds[0].revents != 0 {
            accept_all(&listener, hub);
        }
    }
}

fn accept_all<F: DeviceFactory>(listener: &Listener, hub: &mut Hub<F, SeqConn>) {
    loop {
        match listener.accept() {
            Ok((conn, uid)) => hub.connect(uid, conn),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => {
                eprintln!("spectra-fido-helper: accept failed: {e}");
                return;
            }
        }
    }
}
