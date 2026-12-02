//! AT-SPI numbers and the pure decisions on them (roles, states, the
//! page address), apart from the bus calls so they can be tested.

use std::collections::HashMap;

use super::super::field::FieldKind;
use crate::vault::item::host;

pub const REGISTRY: &str = "org.a11y.atspi.Registry";
pub const ROOT: &str = "/org/a11y/atspi/accessible/root";
pub const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
pub const COLLECTION: &str = "org.a11y.atspi.Collection";
pub const DOCUMENT: &str = "org.a11y.atspi.Document";

/// AtspiRole values.
pub const ROLE_PASSWORD_TEXT: u32 = 40;
pub const ROLE_TEXT: u32 = 61;
pub const ROLE_ENTRY: u32 = 79;
pub const ROLE_DOCUMENT_FRAME: u32 = 82;
pub const ROLE_DOCUMENT_WEB: u32 = 95;

/// AtspiStateType bits.
pub const STATE_DEFUNCT: u32 = 5;
pub const STATE_EDITABLE: u32 = 7;
pub const STATE_FOCUSED: u32 = 12;
pub const STATE_MULTI_LINE: u32 = 17;

/// AtspiCollectionMatchType ALL, AtspiCollectionSortOrder CANONICAL.
pub const MATCH_ALL: i32 = 1;
pub const SORT_CANONICAL: u32 = 1;

/// A state set (`au`, two 32-bit words) has `bit`.
pub fn has_state(states: &[u32], bit: u32) -> bool {
    states
        .get((bit / 32) as usize)
        .is_some_and(|w| w & (1 << (bit % 32)) != 0)
}

/// The state set with only `bit`, as a match rule wants it (`ai`).
pub fn state_set(bit: u32) -> Vec<i32> {
    let mut s = vec![0i32; 2];
    s[(bit / 32) as usize] = (1u32 << (bit % 32)) as i32;
    s
}

/// The kind of a focused object from its role and states.
pub fn kind(role: u32, states: &[u32]) -> FieldKind {
    match role {
        ROLE_PASSWORD_TEXT => FieldKind::Password,
        ROLE_TEXT | ROLE_ENTRY
            if has_state(states, STATE_EDITABLE) && !has_state(states, STATE_MULTI_LINE) =>
        {
            FieldKind::Text
        }
        _ => FieldKind::Other,
    }
}

/// An editable field beats a focused document or frame (Chromium marks
/// its document views focused too).
pub fn rank(k: FieldKind) -> u8 {
    match k {
        FieldKind::Password => 3,
        FieldKind::Text => 2,
        FieldKind::Other => 1,
        FieldKind::Unknown => 0,
    }
}

pub fn is_document(role: u32) -> bool {
    role == ROLE_DOCUMENT_WEB || role == ROLE_DOCUMENT_FRAME
}

/// The page's host and address. The address loses its query and fragment
/// here (they can carry tokens); a login's starts-with, exact and regex
/// rules are checked against what is left.
pub fn page(attrs: &HashMap<String, String>) -> Option<(String, String)> {
    let u = ["DocURL", "URI"]
        .iter()
        .filter_map(|k| attrs.get(*k))
        .find(|u| !u.is_empty())?
        .trim();
    let l = u.to_ascii_lowercase();
    if !(l.starts_with("http://") || l.starts_with("https://")) {
        return None;
    }
    let h = host(u)?;
    let url = u.split(['?', '#']).next().unwrap_or(u).to_string();
    Some((h, url))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn states(bits: &[u32]) -> Vec<u32> {
        let mut s = vec![0u32; 2];
        for b in bits {
            s[(*b / 32) as usize] |= 1 << (b % 32);
        }
        s
    }

    #[test]
    fn kinds_from_role_and_states() {
        let ed = states(&[STATE_EDITABLE, STATE_FOCUSED, 26]);
        assert_eq!(kind(ROLE_PASSWORD_TEXT, &ed), FieldKind::Password);
        assert_eq!(kind(ROLE_ENTRY, &ed), FieldKind::Text);
        assert_eq!(kind(ROLE_TEXT, &ed), FieldKind::Text);
        let ml = states(&[STATE_EDITABLE, STATE_MULTI_LINE]);
        assert_eq!(kind(ROLE_TEXT, &ml), FieldKind::Other);
        assert_eq!(kind(ROLE_TEXT, &states(&[STATE_FOCUSED])), FieldKind::Other);
        assert_eq!(kind(ROLE_DOCUMENT_WEB, &ed), FieldKind::Other);
        assert!(rank(FieldKind::Password) > rank(FieldKind::Other));
        assert!(has_state(&states(&[33]), 33) && !has_state(&[0], 33));
        assert_eq!(state_set(STATE_FOCUSED), vec![1 << 12, 0]);
    }

    #[test]
    fn page_hosts() {
        let a = |k: &str, v: &str| HashMap::from([(k.to_string(), v.to_string())]);
        assert_eq!(
            page(&a("DocURL", "https://login.example.org/a?token=x"))
                .map(|p| p.0)
                .as_deref(),
            Some("login.example.org")
        );
        assert_eq!(
            page(&a("URI", "http://127.0.0.1:8731/login.html"))
                .map(|p| p.0)
                .as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(
            page(&a("URI", "file:///home/x/login.html")).map(|p| p.0),
            None
        );
        assert_eq!(page(&a("URI", "about:blank")).map(|p| p.0), None);
        assert_eq!(page(&a("URI", "")).map(|p| p.0), None);
        assert_eq!(page(&HashMap::new()).map(|p| p.0), None);
        assert_eq!(
            page(&a(
                "DocURL",
                "https://Auth.example.org:8443/login?token=x#y"
            )),
            Some((
                "auth.example.org".into(),
                "https://Auth.example.org:8443/login".into()
            ))
        );
    }
}
