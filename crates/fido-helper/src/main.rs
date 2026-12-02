//! spectra-fido-helper (105 phase 3): the privileged half of Spectra Vault's
//! passkeys. A root system service that owns /dev/uhid and gives each user
//! exactly one virtual FIDO HID device ("Spectra Vault passkeys", USB
//! 1209:5fd0, uniq "spectra-uid-<uid>"), so users never get /dev/uhid itself.
//! The hidraw node gets the seat user's access from systemd's 60-fido-id.rules
//! (ID_SECURITY_TOKEN) + uaccess. NixOS: nix/nixos/fido.nix.
//!
//! Protocol (unix SOCK_SEQPACKET, default /run/spectra-fido/helper.sock,
//! mode 0660, group `--group` (default spectra-fido)):
//! - on connect the peer's uid comes from SO_PEERCRED; uid 0 is closed at once;
//! - one device is created per connection; a newer connection of the same uid
//!   destroys the older device and closes the older connection first;
//! - every host-to-device report (UHID_OUTPUT) is one 64-byte datagram to the
//!   client (a 65-byte report with leading report id 0 loses that byte; other
//!   sizes are dropped with a log line);
//! - every 64-byte datagram from the client is one device-to-host report
//!   (UHID_INPUT2); any other size closes the connection;
//! - hang-up destroys the device. Nothing else: no handshake, no config.
//!
//! Logs go to stderr: uids and sizes, never report contents.

mod server;
mod session;
mod socket;
mod uhid;

use session::hub::Hub;
use uhid::device::KernelFactory;

const USAGE: &str = "usage: spectra-fido-helper [--socket <path>] [--group <name>]";

struct Args {
    socket: String,
    group: String,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        socket: "/run/spectra-fido/helper.sock".into(),
        group: "spectra-fido".into(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let slot = match a.as_str() {
            "--socket" => &mut args.socket,
            "--group" => &mut args.group,
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}")),
        };
        *slot = it.next().ok_or_else(|| format!("{a} needs a value"))?;
    }
    Ok(args)
}

fn log(line: &str) {
    eprintln!("spectra-fido-helper: {line}");
}

fn main() {
    let args = parse_args().unwrap_or_else(|e| {
        eprintln!("spectra-fido-helper: {e}\n{USAGE}");
        std::process::exit(2);
    });
    let gid = socket::group_id(&args.group).unwrap_or_else(|e| {
        log(&format!("group {}: {e}", args.group));
        std::process::exit(1);
    });
    let listener = socket::Listener::bind(&args.socket, Some(gid)).unwrap_or_else(|e| {
        log(&format!("cannot listen on {}: {e}", args.socket));
        std::process::exit(1);
    });
    log(&format!(
        "listening on {} (group {})",
        args.socket, args.group
    ));
    let mut hub = Hub::new(
        KernelFactory {
            path: "/dev/uhid".into(),
        },
        log,
    );
    if let Err(e) = server::run(listener, &mut hub) {
        log(&format!("poll failed: {e}"));
        std::process::exit(1);
    }
}
