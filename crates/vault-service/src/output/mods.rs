//! Held modifiers. Hyprland merges every keyboard's modifiers for its binds
//! and for the keys it passes on, so a key typed through wtype while the
//! user still holds SUPER+SHIFT (from the fill key) arrives as
//! SUPER+SHIFT+<key>: a bind (move to workspace), not a letter. Nothing is
//! typed while one is down. Port `ModifierProbe`; adapter `Evdev` (the
//! kernel's key state per input device, EVIOCGKEY; only where /dev/input is
//! readable, else unknown: Hyprland's IPC doesn't tell). Without it the
//! fill key's release plus `[type] delay_ms` is the only guard.

use std::fs::File;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

pub trait ModifierProbe: Send + Sync {
    /// Some(true): a modifier is down; None: can't tell.
    fn held(&self) -> Option<bool>;
}

/// Tells nothing (tests, and where no device is readable).
pub struct Unknown;

impl ModifierProbe for Unknown {
    fn held(&self) -> Option<bool> {
        None
    }
}

/// How long typing waits for the modifiers to come up.
pub const WAIT: Duration = Duration::from_secs(1);
const POLL: Duration = Duration::from_millis(50);

/// Typing found a modifier still down after `WAIT`: nothing more typed.
#[derive(Debug)]
pub struct Held;

impl std::fmt::Display for Held {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a modifier key is still held: nothing typed")
    }
}

impl std::error::Error for Held {}

/// Waits (up to `bound`) until no modifier is down. False: still down.
/// Unknown counts as up.
pub fn wait_free(probe: &dyn ModifierProbe, bound: Duration) -> bool {
    let start = Instant::now();
    loop {
        if probe.held() != Some(true) {
            return true;
        }
        if start.elapsed() >= bound {
            return false;
        }
        std::thread::sleep(POLL);
    }
}

pub struct Evdev;

// linux/input-event-codes.h: CTRL, SHIFT, ALT, META, left and right.
const MODIFIERS: [usize; 8] = [29, 97, 42, 54, 56, 100, 125, 126];
const KEY_BYTES: usize = 0x300 / 8;
const EVIOCGKEY: rustix::ioctl::Opcode = rustix::ioctl::opcode::read::<[u8; KEY_BYTES]>(b'E', 0x18);

fn any_modifier(bits: &[u8; KEY_BYTES]) -> bool {
    MODIFIERS.iter().any(|&k| bits[k / 8] & (1 << (k % 8)) != 0)
}

impl ModifierProbe for Evdev {
    fn held(&self) -> Option<bool> {
        let mut seen = false;
        for e in std::fs::read_dir("/dev/input").ok()?.flatten() {
            if !e.file_name().to_string_lossy().starts_with("event") {
                continue;
            }
            let Ok(f) = File::options()
                .read(true)
                .custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32)
                .open(e.path())
            else {
                continue;
            };
            // SAFETY: EVIOCGKEY(96) writes at most 96 bytes, the output type.
            let got = unsafe {
                rustix::ioctl::ioctl(
                    &f,
                    rustix::ioctl::Getter::<EVIOCGKEY, [u8; KEY_BYTES]>::new(),
                )
            };
            let Ok(bits) = got else { continue };
            seen = true;
            if any_modifier(&bits) {
                return Some(true);
            }
        }
        seen.then_some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Down until `until`.
    struct Until(Instant);
    impl ModifierProbe for Until {
        fn held(&self) -> Option<bool> {
            Some(Instant::now() < self.0)
        }
    }

    #[test]
    fn waits_for_the_modifiers_then_gives_up() {
        let t = Instant::now();
        assert!(wait_free(
            &Until(t + Duration::from_millis(200)),
            Duration::from_secs(1)
        ));
        assert!(t.elapsed() >= Duration::from_millis(200));
        let t = Instant::now();
        assert!(!wait_free(
            &Until(t + Duration::from_secs(60)),
            Duration::from_millis(150)
        ));
        assert!(t.elapsed() < Duration::from_secs(1));
        assert!(wait_free(&Unknown, Duration::ZERO));
        let calls = Mutex::new(0);
        struct Count<'a>(&'a Mutex<u32>);
        impl ModifierProbe for Count<'_> {
            fn held(&self) -> Option<bool> {
                *self.0.lock().unwrap() += 1;
                Some(false)
            }
        }
        assert!(wait_free(&Count(&calls), Duration::ZERO));
        assert_eq!(*calls.lock().unwrap(), 1);
    }

    #[test]
    fn reads_the_modifier_bits() {
        let mut b = [0u8; KEY_BYTES];
        assert!(!any_modifier(&b));
        b[30 / 8] |= 1 << (30 % 8); // KEY_A
        assert!(!any_modifier(&b));
        b[125 / 8] |= 1 << (125 % 8); // KEY_LEFTMETA
        assert!(any_modifier(&b));
    }
}
