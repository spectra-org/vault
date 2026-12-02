//! The ssh-agent wire format (105; draft-miller-ssh-agent): frames of a
//! u32 length and a message type, strings as u32 length + bytes.

pub const FAILURE: u8 = 5;
pub const SUCCESS: u8 = 6;
pub const REQUEST_IDENTITIES: u8 = 11;
pub const IDENTITIES_ANSWER: u8 = 12;
pub const SIGN_REQUEST: u8 = 13;
pub const SIGN_RESPONSE: u8 = 14;
pub const EXTENSION: u8 = 27;

pub const RSA_SHA2_256: u32 = 2;
pub const RSA_SHA2_512: u32 = 4;

/// The largest message we read (OpenSSH's agent uses 256 KiB).
pub const MAX: usize = 256 * 1024;

pub struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn u8(&mut self) -> Option<u8> {
        let (b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*b)
    }

    pub fn u32(&mut self) -> Option<u32> {
        let (b, rest) = self.0.split_at_checked(4)?;
        self.0 = rest;
        Some(u32::from_be_bytes(b.try_into().ok()?))
    }

    pub fn string(&mut self) -> Option<&'a [u8]> {
        let n = self.u32()? as usize;
        let (b, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(b)
    }
}

#[derive(Default)]
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn u8(&mut self, b: u8) -> &mut Self {
        self.0.push(b);
        self
    }

    pub fn u32(&mut self, n: u32) -> &mut Self {
        self.0.extend_from_slice(&n.to_be_bytes());
        self
    }

    pub fn string(&mut self, s: &[u8]) -> &mut Self {
        self.u32(s.len() as u32);
        self.0.extend_from_slice(s);
        self
    }

    /// The message as a frame (length first).
    pub fn frame(&self) -> Vec<u8> {
        let mut f = (self.0.len() as u32).to_be_bytes().to_vec();
        f.extend_from_slice(&self.0);
        f
    }
}

pub fn simple(kind: u8) -> Vec<u8> {
    Writer::default().u8(kind).frame()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut w = Writer::default();
        w.u8(SIGN_REQUEST)
            .string(b"key")
            .string(b"data")
            .u32(RSA_SHA2_512);
        let f = w.frame();
        assert_eq!(&f[..4], &(f.len() as u32 - 4).to_be_bytes());
        let mut r = Reader(&f[4..]);
        assert_eq!(r.u8(), Some(SIGN_REQUEST));
        assert_eq!(r.string(), Some(&b"key"[..]));
        assert_eq!(r.string(), Some(&b"data"[..]));
        assert_eq!(r.u32(), Some(4));
        assert_eq!(r.u8(), None);
        assert_eq!(Reader(&[0, 0, 0, 9, 1]).string(), None);
    }
}
