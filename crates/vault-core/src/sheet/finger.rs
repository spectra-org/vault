//! The finger on a sheet (FV2, decision 171): what the reader does now, as
//! the service tells the sheets app. The service runs fprintd itself; the
//! sheet only shows this and never reports a match on its own word.

use serde::{Deserialize, Serialize};

/// The reader's state on an unlock (VK1), passkey (PK1, PN1) sheet or
/// the autofill bubble's inline unlock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FingerState {
    /// Waiting for a finger ("Touch the reader").
    #[default]
    Waiting,
    /// A finger is on the reader.
    Reading,
    /// The scan was not usable (`hint` says why); it listens again.
    Retry,
    /// Not a match; `tries_left` more before the finger is off.
    NoMatch,
    /// Off after too many no-matches: the PIN or master password now.
    Off,
    /// The reader can't be used (none, busy, no finger enrolled, denied).
    Unavailable,
    /// A match: unlocked (VK1) or verified (PK1).
    Matched,
    /// Fingerprint unlock is on, but no key is held for this account (the
    /// service restarted, the key expired, was forgotten or 3 fingers
    /// failed): the master password or PIN once (`why`).
    NeedsUnlock,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finger {
    pub state: FingerState,
    #[serde(default)]
    pub tries_left: u8,
    /// Retry: "center", "short", "remove", "again"; Unavailable: "busy",
    /// "no_reader", "no_fingers", "denied", "no_service", "other".
    #[serde(default)]
    pub hint: String,
    /// NeedsUnlock: "restart", "expired", "forgotten", "tries", "sleep".
    #[serde(default)]
    pub why: String,
    /// How long a finger unlocks after the next unlock (hours).
    #[serde(default)]
    pub max_age_h: u32,
}

impl Finger {
    pub fn new(state: FingerState) -> Self {
        Self {
            state,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_shape() {
        let f = Finger {
            state: FingerState::NoMatch,
            tries_left: 2,
            ..Default::default()
        };
        let s = serde_json::to_string(&f).unwrap();
        assert_eq!(
            s,
            r#"{"state":"no_match","tries_left":2,"hint":"","why":"","max_age_h":0}"#
        );
        let back: Finger =
            serde_json::from_str(r#"{"state":"needs_unlock","why":"restart"}"#).unwrap();
        assert_eq!(back.state, FingerState::NeedsUnlock);
        assert_eq!(back.why, "restart");
    }
}
