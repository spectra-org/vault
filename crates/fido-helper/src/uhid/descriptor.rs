//! The virtual key's identity: a FIDO HID report descriptor (usage page
//! 0xF1D0, 64-byte input and output reports, no report ids) and a stable
//! USB identity from the pid.codes test range.

use super::event::{BUS_USB, DeviceInfo};

pub const FIDO_DESCRIPTOR: [u8; 34] = [
    0x06, 0xD0, 0xF1, // Usage Page (FIDO Alliance)
    0x09, 0x01, // Usage (CTAPHID)
    0xA1, 0x01, // Collection (Application)
    0x09, 0x20, //   Usage (Input Report Data)
    0x15, 0x00, //   Logical Minimum (0)
    0x26, 0xFF, 0x00, //   Logical Maximum (255)
    0x75, 0x08, //   Report Size (8)
    0x95, 0x40, //   Report Count (64)
    0x81, 0x02, //   Input (Data, Var, Abs)
    0x09, 0x21, //   Usage (Output Report Data)
    0x15, 0x00, //   Logical Minimum (0)
    0x26, 0xFF, 0x00, //   Logical Maximum (255)
    0x75, 0x08, //   Report Size (8)
    0x95, 0x40, //   Report Count (64)
    0x91, 0x02, //   Output (Data, Var, Abs)
    0xC0, // End Collection
];

pub const REPORT_LEN: usize = 64;
pub const VENDOR: u32 = 0x1209;
pub const PRODUCT: u32 = 0x5fd0;

/// The device a user gets.
pub fn device_for(uid: u32) -> DeviceInfo {
    DeviceInfo {
        name: "Spectra Vault passkeys".into(),
        uniq: format!("spectra-uid-{uid}"),
        bus: BUS_USB,
        vendor: VENDOR,
        product: PRODUCT,
        version: 1,
        descriptor: FIDO_DESCRIPTOR.to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_is_the_fido_one() {
        assert_eq!(&FIDO_DESCRIPTOR[..3], &[0x06, 0xD0, 0xF1]);
        assert_eq!(FIDO_DESCRIPTOR[FIDO_DESCRIPTOR.len() - 1], 0xC0);
    }

    #[test]
    fn uniq_names_the_uid() {
        let d = device_for(1001);
        assert_eq!(d.uniq, "spectra-uid-1001");
        assert_eq!((d.vendor, d.product), (0x1209, 0x5fd0));
    }
}
