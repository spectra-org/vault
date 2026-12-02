//! The `struct uhid_event` wire layout (linux/uhid.h), as plain byte offsets.
//! Every event to and from /dev/uhid is one buffer of `EVENT_SIZE` bytes:
//! a native-endian u32 type, then the packed request.

/// sizeof(struct uhid_event) (checked against linux/uhid.h with gcc).
pub const EVENT_SIZE: usize = 4380;
/// UHID_DATA_MAX and HID_MAX_DESCRIPTOR_SIZE.
pub const DATA_MAX: usize = 4096;

pub const DESTROY: u32 = 1;
pub const START: u32 = 2;
pub const STOP: u32 = 3;
pub const OPEN: u32 = 4;
pub const CLOSE: u32 = 5;
pub const OUTPUT: u32 = 6;
pub const GET_REPORT: u32 = 9;
pub const GET_REPORT_REPLY: u32 = 10;
pub const CREATE2: u32 = 11;
pub const INPUT2: u32 = 12;
pub const SET_REPORT: u32 = 13;
pub const SET_REPORT_REPLY: u32 = 14;

// struct uhid_create2_req, offsets from the event start.
const C2_NAME: usize = 4; // [u8; 128]
const C2_PHYS: usize = 132; // [u8; 64]
const C2_UNIQ: usize = 196; // [u8; 64]
const C2_RD_SIZE: usize = 260; // u16
const C2_BUS: usize = 262; // u16
const C2_VENDOR: usize = 264; // u32
const C2_PRODUCT: usize = 268; // u32
const C2_VERSION: usize = 272; // u32
const C2_COUNTRY: usize = 276; // u32
const C2_RD_DATA: usize = 280; // [u8; 4096]

// struct uhid_input2_req.
const IN2_SIZE: usize = 4; // u16
const IN2_DATA: usize = 6;

// struct uhid_output_req.
const OUT_DATA: usize = 4;
const OUT_SIZE: usize = 4 + DATA_MAX; // u16

// get_report / set_report requests and their replies share id at 4, err at 8.
const REQ_ID: usize = 4;
const REPLY_ERR: usize = 8;

pub const BUS_USB: u16 = 3;

/// What the virtual device is called and looks like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub name: String,
    pub uniq: String,
    pub bus: u16,
    pub vendor: u32,
    pub product: u32,
    pub version: u32,
    pub descriptor: Vec<u8>,
}

/// An event the kernel sent us.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KernelEvent {
    Start,
    Stop,
    Open,
    Close,
    /// Host to device: the report bytes as the kernel gave them.
    Output(Vec<u8>),
    GetReport {
        id: u32,
    },
    SetReport {
        id: u32,
    },
    Other(u32),
}

fn new_event(kind: u32) -> Vec<u8> {
    let mut buf = vec![0u8; EVENT_SIZE];
    put_u32(&mut buf, 0, kind);
    buf
}

fn put_u16(buf: &mut [u8], at: usize, v: u16) {
    buf[at..at + 2].copy_from_slice(&v.to_ne_bytes());
}

fn put_u32(buf: &mut [u8], at: usize, v: u32) {
    buf[at..at + 4].copy_from_slice(&v.to_ne_bytes());
}

fn get_u16(buf: &[u8], at: usize) -> u16 {
    u16::from_ne_bytes([buf[at], buf[at + 1]])
}

fn get_u32(buf: &[u8], at: usize) -> u32 {
    u32::from_ne_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]])
}

/// Copies `s` into a fixed C string field, always leaving a trailing NUL.
fn put_str(buf: &mut [u8], at: usize, cap: usize, s: &str) {
    let n = s.len().min(cap - 1);
    buf[at..at + n].copy_from_slice(&s.as_bytes()[..n]);
}

/// UHID_CREATE2 for `info`.
pub fn create2(info: &DeviceInfo) -> Vec<u8> {
    assert!(
        info.descriptor.len() <= DATA_MAX,
        "report descriptor too long"
    );
    let mut buf = new_event(CREATE2);
    put_str(&mut buf, C2_NAME, 128, &info.name);
    put_str(&mut buf, C2_PHYS, 64, "spectra-fido-helper");
    put_str(&mut buf, C2_UNIQ, 64, &info.uniq);
    put_u16(&mut buf, C2_RD_SIZE, info.descriptor.len() as u16);
    put_u16(&mut buf, C2_BUS, info.bus);
    put_u32(&mut buf, C2_VENDOR, info.vendor);
    put_u32(&mut buf, C2_PRODUCT, info.product);
    put_u32(&mut buf, C2_VERSION, info.version);
    put_u32(&mut buf, C2_COUNTRY, 0);
    buf[C2_RD_DATA..C2_RD_DATA + info.descriptor.len()].copy_from_slice(&info.descriptor);
    buf
}

/// UHID_INPUT2 carrying `data` (device to host).
pub fn input2(data: &[u8]) -> Vec<u8> {
    assert!(data.len() <= DATA_MAX, "input report too long");
    let mut buf = new_event(INPUT2);
    put_u16(&mut buf, IN2_SIZE, data.len() as u16);
    buf[IN2_DATA..IN2_DATA + data.len()].copy_from_slice(data);
    buf
}

pub fn destroy() -> Vec<u8> {
    new_event(DESTROY)
}

/// UHID_GET_REPORT_REPLY / UHID_SET_REPORT_REPLY: request `id` failed with `err`.
pub fn report_error(reply: u32, id: u32, err: u16) -> Vec<u8> {
    let mut buf = new_event(reply);
    put_u32(&mut buf, REQ_ID, id);
    put_u16(&mut buf, REPLY_ERR, err);
    buf
}

/// Reads one event the kernel wrote (short reads are zero-extended, as the
/// header says user space shall do).
pub fn decode(raw: &[u8]) -> Option<KernelEvent> {
    if raw.len() < 4 {
        return None;
    }
    let mut buf = vec![0u8; EVENT_SIZE];
    let n = raw.len().min(EVENT_SIZE);
    buf[..n].copy_from_slice(&raw[..n]);
    Some(match get_u32(&buf, 0) {
        START => KernelEvent::Start,
        STOP => KernelEvent::Stop,
        OPEN => KernelEvent::Open,
        CLOSE => KernelEvent::Close,
        OUTPUT => {
            let size = (get_u16(&buf, OUT_SIZE) as usize).min(DATA_MAX);
            KernelEvent::Output(buf[OUT_DATA..OUT_DATA + size].to_vec())
        }
        GET_REPORT => KernelEvent::GetReport {
            id: get_u32(&buf, REQ_ID),
        },
        SET_REPORT => KernelEvent::SetReport {
            id: get_u32(&buf, REQ_ID),
        },
        other => KernelEvent::Other(other),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> DeviceInfo {
        DeviceInfo {
            name: "Spectra Vault passkeys".into(),
            uniq: "spectra-uid-1000".into(),
            bus: BUS_USB,
            vendor: 0x1209,
            product: 0x5fd0,
            version: 1,
            descriptor: vec![0x06, 0xd0, 0xf1],
        }
    }

    #[test]
    fn layout_matches_linux_uhid_h() {
        // DATA_MAX + 4 type + the largest request; offsets printed by gcc.
        assert_eq!(EVENT_SIZE, 4380);
        assert_eq!(C2_RD_SIZE, 260);
        assert_eq!(C2_RD_DATA, 280);
        assert_eq!(C2_RD_DATA + DATA_MAX, 4376);
        assert_eq!(OUT_SIZE, 4100);
        assert_eq!(C2_COUNTRY + 4, C2_RD_DATA);
    }

    #[test]
    fn every_event_is_full_size() {
        assert_eq!(create2(&info()).len(), EVENT_SIZE);
        assert_eq!(input2(&[1; 64]).len(), EVENT_SIZE);
        assert_eq!(destroy().len(), EVENT_SIZE);
        assert_eq!(report_error(GET_REPORT_REPLY, 7, 5).len(), EVENT_SIZE);
    }

    #[test]
    fn create2_fields() {
        let ev = create2(&info());
        assert_eq!(get_u32(&ev, 0), CREATE2);
        assert_eq!(&ev[C2_NAME..C2_NAME + 22], b"Spectra Vault passkeys");
        assert_eq!(ev[C2_NAME + 22], 0);
        assert_eq!(&ev[C2_UNIQ..C2_UNIQ + 16], b"spectra-uid-1000");
        assert_eq!(get_u16(&ev, C2_RD_SIZE), 3);
        assert_eq!(get_u16(&ev, C2_BUS), 3);
        assert_eq!(get_u32(&ev, C2_VENDOR), 0x1209);
        assert_eq!(get_u32(&ev, C2_PRODUCT), 0x5fd0);
        assert_eq!(&ev[C2_RD_DATA..C2_RD_DATA + 3], &[0x06, 0xd0, 0xf1]);
    }

    #[test]
    fn long_names_keep_a_nul() {
        let mut i = info();
        i.uniq = "x".repeat(200);
        let ev = create2(&i);
        assert_eq!(ev[C2_UNIQ + 63], 0);
        assert_eq!(ev[C2_UNIQ + 62], b'x');
    }

    #[test]
    fn input2_fields() {
        let ev = input2(&[0xab; 64]);
        assert_eq!(get_u32(&ev, 0), INPUT2);
        assert_eq!(get_u16(&ev, IN2_SIZE), 64);
        assert!(ev[IN2_DATA..IN2_DATA + 64].iter().all(|&b| b == 0xab));
        assert_eq!(ev[IN2_DATA + 64], 0);
    }

    #[test]
    fn report_error_fields() {
        let ev = report_error(SET_REPORT_REPLY, 42, 5);
        assert_eq!(get_u32(&ev, 0), SET_REPORT_REPLY);
        assert_eq!(get_u32(&ev, REQ_ID), 42);
        assert_eq!(get_u16(&ev, REPLY_ERR), 5);
    }

    #[test]
    fn decodes_output() {
        let mut ev = new_event(OUTPUT);
        ev[OUT_DATA..OUT_DATA + 65].copy_from_slice(&[7; 65]);
        put_u16(&mut ev, OUT_SIZE, 65);
        assert_eq!(decode(&ev), Some(KernelEvent::Output(vec![7; 65])));
    }

    #[test]
    fn decodes_requests_and_short_reads() {
        let mut ev = new_event(GET_REPORT);
        put_u32(&mut ev, REQ_ID, 9);
        assert_eq!(decode(&ev[..10]), Some(KernelEvent::GetReport { id: 9 }));
        assert_eq!(decode(&START.to_ne_bytes()), Some(KernelEvent::Start));
        assert_eq!(decode(&99u32.to_ne_bytes()), Some(KernelEvent::Other(99)));
        assert_eq!(decode(&[1, 2]), None);
    }

    #[test]
    fn output_size_is_clamped() {
        let mut ev = new_event(OUTPUT);
        put_u16(&mut ev, OUT_SIZE, u16::MAX);
        match decode(&ev) {
            Some(KernelEvent::Output(d)) => assert_eq!(d.len(), DATA_MAX),
            other => panic!("{other:?}"),
        }
    }
}
