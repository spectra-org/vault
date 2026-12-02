//! Which focused fields are login fields, from what
//! AT-SPI says of them: the role, the states, and whether a password field
//! sits nearby. Never the field's text or name. Pure, so the user's probe
//! lines can be tests (vesktop with
//! `--force-renderer-accessibility`: `entry` + `password text` with the
//! password field nearby, host from `URI` (discord.com); Zen with
//! `GNOME_ACCESSIBILITY=1`: the same roles, host from `DocURL`).

use super::atspi::wire::{
    ROLE_ENTRY, ROLE_PASSWORD_TEXT, ROLE_TEXT, STATE_EDITABLE, STATE_MULTI_LINE, has_state,
};

/// A login field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginField {
    Username,
    Password,
    /// A one-line field right after a fill in the same window: the code step.
    Code,
}

impl LoginField {
    pub fn word(self) -> &'static str {
        match self {
            LoginField::Username => "username",
            LoginField::Password => "password",
            LoginField::Code => "code",
        }
    }
}

/// An editable one-line text field.
pub fn one_line(role: u32, states: &[u32]) -> bool {
    matches!(role, ROLE_TEXT | ROLE_ENTRY)
        && has_state(states, STATE_EDITABLE)
        && !has_state(states, STATE_MULTI_LINE)
}

/// The focused field's login kind: a password field; a one-line field with
/// a password field nearby (the user name); a one-line field without one
/// while a code step is open; else none.
pub fn login_field(
    role: u32,
    states: &[u32],
    password_near: bool,
    code_step: bool,
) -> Option<LoginField> {
    if role == ROLE_PASSWORD_TEXT {
        return Some(LoginField::Password);
    }
    if !one_line(role, states) {
        return None;
    }
    if password_near {
        Some(LoginField::Username)
    } else if code_step {
        Some(LoginField::Code)
    } else {
        None
    }
}

/// Words that mark a one-time-code field in its name, description or
/// attributes (id, placeholder, autocomplete).
const CODE_WORDS: [&str; 10] = [
    "otp",
    "one-time-code",
    "onetimecode",
    "one_time",
    "2fa",
    "mfa",
    "two-factor",
    "verification",
    "authenticator",
    "code",
];

/// Whether a field looks like a one-time-code field, from its accessible
/// name, description and attribute values (read for this only and
/// reduced to this answer; never kept, never logged).
pub fn code_like<'a>(texts: impl IntoIterator<Item = &'a str>) -> bool {
    texts.into_iter().any(|t| {
        let t = t.to_lowercase();
        CODE_WORDS.iter().any(|w| t.contains(w))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_fields() {
        assert!(code_like(["Enter the code from your app"]));
        assert!(code_like(["", "one-time-code"]));
        assert!(code_like(["totp"]));
        assert!(code_like(["Verification"]));
        assert!(code_like(["2FA token"]));
        assert!(!code_like(["Search", "q"]));
        assert!(!code_like(["Email address", "username"]));
        assert!(!code_like(Vec::<&str>::new()));
    }
    use crate::autofill::atspi::wire::{ROLE_DOCUMENT_WEB, STATE_FOCUSED};

    fn states(bits: &[u32]) -> Vec<u32> {
        let mut s = vec![0u32; 2];
        for b in bits {
            s[(*b / 32) as usize] |= 1 << (b % 32);
        }
        s
    }

    /// Real probe lines: vesktop's username `entry` and
    /// `password text`, "password field nearby"; Zen the same.
    #[test]
    fn the_probe_lines() {
        let focused_entry = states(&[STATE_EDITABLE, STATE_FOCUSED, 41]);
        assert_eq!(
            login_field(ROLE_ENTRY, &focused_entry, true, false),
            Some(LoginField::Username)
        );
        assert_eq!(
            login_field(ROLE_PASSWORD_TEXT, &focused_entry, true, false),
            Some(LoginField::Password)
        );
        // A search box (no password nearby) is no login field.
        assert_eq!(login_field(ROLE_ENTRY, &focused_entry, false, false), None);
        // …unless a fill just happened there: the code step.
        assert_eq!(
            login_field(ROLE_TEXT, &focused_entry, false, true),
            Some(LoginField::Code)
        );
        // A message box (multi-line) never.
        let ml = states(&[STATE_EDITABLE, STATE_FOCUSED, STATE_MULTI_LINE]);
        assert_eq!(login_field(ROLE_TEXT, &ml, true, true), None);
        // A read-only text, a document.
        assert_eq!(
            login_field(ROLE_TEXT, &states(&[STATE_FOCUSED]), true, true),
            None
        );
        assert_eq!(
            login_field(ROLE_DOCUMENT_WEB, &focused_entry, true, true),
            None
        );
        assert_eq!(LoginField::Code.word(), "code");
    }
}
