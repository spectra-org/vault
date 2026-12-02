//! Pure translation between kernel events and client datagrams.

use crate::uhid::descriptor::REPORT_LEN;
use crate::uhid::event::{self, KernelEvent};

/// EIO: what GET/SET_REPORT requests get (a FIDO key has no feature reports).
const EIO: u16 = 5;

#[derive(Debug, PartialEq, Eq)]
pub enum Reaction {
    /// Send this report to the user's connection.
    ToClient([u8; REPORT_LEN]),
    /// Write this event back to the kernel.
    ToKernel(Vec<u8>),
    /// Note it in the log (never report contents).
    Log(String),
    Nothing,
}

/// What a kernel event turns into.
pub fn on_kernel(ev: KernelEvent) -> Reaction {
    match ev {
        KernelEvent::Output(data) => match output_report(&data) {
            Some(report) => Reaction::ToClient(report),
            None => Reaction::Log(format!("ignored an output report of {} bytes", data.len())),
        },
        KernelEvent::GetReport { id } => {
            Reaction::ToKernel(event::report_error(event::GET_REPORT_REPLY, id, EIO))
        }
        KernelEvent::SetReport { id } => {
            Reaction::ToKernel(event::report_error(event::SET_REPORT_REPLY, id, EIO))
        }
        KernelEvent::Start | KernelEvent::Stop | KernelEvent::Open | KernelEvent::Close => {
            Reaction::Nothing
        }
        KernelEvent::Other(kind) => Reaction::Log(format!("ignored uhid event {kind}")),
    }
}

/// A host-to-device report as the client gets it: 64 bytes, or 65 with the
/// leading report id 0 (hidraw writes of unnumbered reports) stripped.
pub fn output_report(data: &[u8]) -> Option<[u8; REPORT_LEN]> {
    let body = match data.len() {
        REPORT_LEN => data,
        65 if data[0] == 0 => &data[1..],
        _ => return None,
    };
    body.try_into().ok()
}

/// The UHID_INPUT2 for a client datagram; None (close the connection) for
/// anything but exactly 64 bytes.
pub fn on_datagram(data: &[u8]) -> Option<Vec<u8>> {
    (data.len() == REPORT_LEN).then(|| event::input2(data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_of_64_passes_through() {
        let r = on_kernel(KernelEvent::Output(vec![3; 64]));
        assert_eq!(r, Reaction::ToClient([3; 64]));
    }

    #[test]
    fn output_of_65_drops_report_id_zero() {
        let mut d = vec![0u8];
        d.extend([9u8; 64]);
        assert_eq!(
            on_kernel(KernelEvent::Output(d)),
            Reaction::ToClient([9; 64])
        );
    }

    #[test]
    fn other_sizes_are_logged_not_sent() {
        let mut d = vec![1u8];
        d.extend([9u8; 64]);
        assert!(matches!(
            on_kernel(KernelEvent::Output(d)),
            Reaction::Log(_)
        ));
        assert!(matches!(
            on_kernel(KernelEvent::Output(vec![0; 10])),
            Reaction::Log(_)
        ));
    }

    #[test]
    fn report_requests_get_an_error_reply() {
        let r = on_kernel(KernelEvent::GetReport { id: 4 });
        assert_eq!(
            r,
            Reaction::ToKernel(event::report_error(event::GET_REPORT_REPLY, 4, 5))
        );
        let r = on_kernel(KernelEvent::SetReport { id: 6 });
        assert_eq!(
            r,
            Reaction::ToKernel(event::report_error(event::SET_REPORT_REPLY, 6, 5))
        );
    }

    #[test]
    fn lifecycle_events_are_quiet() {
        for ev in [
            KernelEvent::Start,
            KernelEvent::Stop,
            KernelEvent::Open,
            KernelEvent::Close,
        ] {
            assert_eq!(on_kernel(ev), Reaction::Nothing);
        }
    }

    #[test]
    fn datagrams_must_be_64_bytes() {
        assert_eq!(on_datagram(&[5; 64]), Some(event::input2(&[5; 64])));
        assert_eq!(on_datagram(&[5; 63]), None);
        assert_eq!(on_datagram(&[5; 65]), None);
        assert_eq!(on_datagram(&[]), None);
    }
}
