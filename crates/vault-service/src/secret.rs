//! A secret in memory (105): locked into RAM (no swap) while it lives,
//! zeroed when dropped, never printed. Decrypted passwords, notes, TOTP
//! seeds, keys and the master password while it is used all live in one.

use zeroize::Zeroize;

pub struct Secret {
    bytes: Box<[u8]>,
    locked: bool,
}

impl Secret {
    pub fn new(mut v: Vec<u8>) -> Self {
        // A boxed slice is never reallocated, so the lock stays on it.
        let bytes = std::mem::take(&mut v).into_boxed_slice();
        v.zeroize();
        let locked = !bytes.is_empty()
            // SAFETY: the range is this live allocation; munlock in Drop.
            && unsafe { rustix::mm::mlock(bytes.as_ptr() as *mut _, bytes.len()) }.is_ok();
        Self { bytes, locked }
    }

    pub fn text(s: String) -> Self {
        Self::new(s.into_bytes())
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The text (lossy for bytes that are not UTF-8: never for our fields).
    pub fn expose(&self) -> &str {
        std::str::from_utf8(&self.bytes).unwrap_or("")
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn duplicate(&self) -> Self {
        Self::new(self.bytes.to_vec())
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.bytes.zeroize();
        if self.locked {
            // SAFETY: the same range mlock took.
            let _ = unsafe { rustix::mm::munlock(self.bytes.as_ptr() as *mut _, self.bytes.len()) };
        }
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

impl PartialEq for Secret {
    fn eq(&self, other: &Self) -> bool {
        use subtle_eq::ct_eq;
        ct_eq(&self.bytes, &other.bytes)
    }
}

pub(crate) mod subtle_eq {
    /// Equal in time independent of where they differ.
    pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
        a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_prints_and_compares() {
        let s = Secret::text("hunter2".into());
        assert_eq!(format!("{s:?}"), "Secret(***)");
        assert_eq!(s.expose(), "hunter2");
        assert_eq!(s, Secret::text("hunter2".into()));
        assert_ne!(s, Secret::text("hunter3".into()));
        assert!(Secret::new(Vec::new()).is_empty());
        assert_eq!(s.duplicate().expose(), "hunter2");
    }
}
