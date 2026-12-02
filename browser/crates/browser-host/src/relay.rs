//! The host's two directions. The browser's stdin → the module's service
//! (or a reply); each service's socket → stdout. A service that is not
//! there yet is tried again every few seconds; the extension hears `up`
//! and `down`. The host ends when the browser closes stdin.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;

use crate::frame;
use crate::route::{self, Route};

/// Between tries to reach a service.
const RETRY: Duration = Duration::from_secs(2);

/// What every thread writes to (stdout, framed).
pub type Out = Arc<Mutex<Box<dyn Write + Send>>>;

pub fn send(out: &Out, v: &Value) {
    let mut o = out.lock().unwrap();
    let _ = frame::write(&mut *o, v.to_string().as_bytes());
}

/// One module's link to its service: its socket and how it says hello.
pub struct Link {
    pub module: &'static str,
    pub socket: PathBuf,
    /// The first line on a new connection.
    pub hello: String,
    pub conn: Mutex<Option<UnixStream>>,
}

impl Link {
    /// Writes a line to the service; dropped while it is not there.
    pub fn write(&self, line: &str) {
        let mut c = self.conn.lock().unwrap();
        if let Some(s) = c.as_mut()
            && s.write_all(line.as_bytes()).is_err()
        {
            *c = None;
        }
    }

    /// One try to reach the service: the reading half when it answered.
    /// Called once before the browser's first message is read, so that one
    /// isn't dropped while the link is still being made.
    pub fn connect(&self, out: &Out) -> Option<UnixStream> {
        let mut s = UnixStream::connect(&self.socket).ok()?;
        s.write_all(self.hello.as_bytes()).ok()?;
        let r = s.try_clone().ok()?;
        *self.conn.lock().unwrap() = Some(s);
        send(out, &route::status(self.module, true));
        Some(r)
    }

    /// Relays the service's lines to `out` (from `first`, a connection
    /// already made), connecting again after a drop.
    pub fn run(self: Arc<Self>, out: Out, first: Option<UnixStream>) {
        let mut said = first.as_ref().map(|_| true);
        let mut next = first;
        loop {
            if let Some(r) = next.take().or_else(|| self.connect(&out)) {
                said = Some(true);
                self.relay(r, &out);
                *self.conn.lock().unwrap() = None;
            }
            if said != Some(false) {
                send(&out, &route::status(self.module, false));
                said = Some(false);
            }
            std::thread::sleep(RETRY);
        }
    }

    fn relay(&self, r: impl Read, out: &Out) {
        for line in BufReader::new(r).lines() {
            let Ok(line) = line else { return };
            if let Some(v) = route::from_service(self.module, &line) {
                send(out, &v);
            }
        }
    }
}

/// Reads the browser's messages until it closes the port.
pub fn from_browser(input: &mut impl Read, links: &[Arc<Link>], out: &Out) {
    loop {
        let msg = match frame::read(input) {
            Ok(Some(m)) => m,
            Ok(None) => return,
            Err(e) => {
                eprintln!("spectra-browser-host: {e}");
                return;
            }
        };
        match route::from_extension(&msg) {
            Route::Service(m, line) => {
                if let Some(l) = links.iter().find(|l| l.module == m) {
                    l.write(&line);
                }
            }
            Route::Reply(v) => send(out, &v),
            Route::Drop(why) => eprintln!("spectra-browser-host: dropped a message ({why})"),
        }
    }
}
