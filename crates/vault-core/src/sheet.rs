//! The vault's own sheets: questions the
//! service asks the user in its own small Quickshell process (the sheets
//! app, `vault-sheets.qml`), never in the shell. Secrets typed there (the
//! master password, a PIN) go straight back to the service; the shell only
//! asks for an unlock (`unlock_ask`) and sees the account turn unlocked.
//!
//! Service → sheets app: `{"type":"sheet","id":7,"kind":"unlock",…}`,
//! `{"type":"sheet_gone","id":7}`. Sheets app → service:
//! `{"type":"sheet_answer","id":7,"ok":true,…}` (see [`Answer`]).

use serde::{Deserialize, Serialize};

use crate::model::ItemRow;
use crate::protocol::Method;

mod finger;
pub use finger::{Finger, FingerState};

/// What a sheet asks. `kind` on the wire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Sheet {
    /// A short note on the focused monitor (no keyboard, no answer), e.g.
    /// "No login field here" from the fill key; it goes by itself.
    Hint { text: String },
    /// VK1: unlock one account. `error`: the last try's problem (the same
    /// sheet id comes again with it after a wrong password).
    Unlock {
        account: String,
        #[serde(default)]
        email: String,
        #[serde(default)]
        server: String,
        /// A PIN is set: the sheet starts on the PIN field.
        #[serde(default)]
        pin: bool,
        /// Why: "Spectra launcher", "login.microsoft.com needs a passkey".
        #[serde(default)]
        reason: String,
        #[serde(default)]
        error: String,
        /// The finger (FV2): None while fingerprint unlock is off.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finger: Option<Finger>,
    },
    /// PK1: sign in to `rp` with one of `choices` (empty: "no passkey for
    /// this site"). `verify`: ask for the PIN or master password too
    /// (`[vault.passkeys] verify = "always"`); else Continue verifies.
    Passkey {
        rp: String,
        #[serde(default)]
        choices: Vec<PasskeyChoice>,
        #[serde(default)]
        verify: bool,
        #[serde(default)]
        error: String,
        /// With `verify`: a finger verifies too (FV2); the answer then
        /// has `method` "fingerprint" and only counts after the service saw
        /// the match itself.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finger: Option<Finger>,
    },
    /// PN1: save a new passkey for `rp` on one of `targets` (existing
    /// logins) or as a new login in one of `accounts` (choice
    /// `new:<account>`).
    PasskeySave {
        rp: String,
        #[serde(default)]
        user: String,
        #[serde(default)]
        targets: Vec<SaveTarget>,
        #[serde(default)]
        accounts: Vec<String>,
        #[serde(default)]
        verify: bool,
        #[serde(default)]
        error: String,
        /// With `verify`: a finger verifies too, as on PK1.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finger: Option<Finger>,
    },
    /// SS1: the SSH agent wants a key.
    Ssh {
        key: String,
        account: String,
        fingerprint: String,
        program: String,
        #[serde(default)]
        host_key: String,
        /// Seconds until it is denied by itself.
        timeout_s: u32,
    },
    /// WL1: fill a login into the focused app (autofill): `app` its class,
    /// `host` a page host when known. Choice: the row id; `action` in the
    /// answer's `choice` suffix is the caller's business (see Answer).
    WhichLogin {
        app: String,
        #[serde(default)]
        host: String,
        #[serde(default)]
        password_field: bool,
        #[serde(default)]
        choices: Vec<ItemRow>,
        /// The search the sheet opens with (a `fill_request`: the host).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        query: String,
        /// Asked by the app itself (`fill_request`, VS1): `app` is its name,
        /// and "type" types even with `[type] enable` off.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        request: bool,
    },
    /// AF1: the autofill bubble under the focused login field.
    /// Not modal: the sheets app shows it beside any other sheet, without
    /// the keyboard unless `keyboard` (the fill key, or the locked state's
    /// PIN). Answers: `<row id>|fill`, `<row id>|code`, `unlock` (+
    /// `secret`, `method`; `choice` "unlock:<account>"), `other` (every
    /// login, WL1), `app` (the Passwords app); `ok` false: dismissed.
    Autofill {
        /// The window's class and the page host ("" unknown).
        app: String,
        #[serde(default)]
        host: String,
        /// The field on the screen, in the compositor's global logical
        /// coordinates (the bubble goes under it, or above at the bottom).
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        /// "username" | "password" | "code".
        field: String,
        /// The logins for this window, best first (empty while locked or on
        /// the code step).
        #[serde(default)]
        choices: Vec<ItemRow>,
        /// The code step: the item just filled here and its code.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<Box<crate::model::Code>>,
        #[serde(default)]
        code_item: String,
        #[serde(default)]
        code_id: String,
        /// Locked: the account to unlock here (PIN or master password).
        #[serde(default)]
        locked: String,
        #[serde(default)]
        pin: bool,
        /// A passkey for this site exists (its user name): the page's own
        /// passkey button starts it (then PK1).
        #[serde(default)]
        passkey: String,
        /// The bubble takes the keyboard.
        #[serde(default)]
        keyboard: bool,
        #[serde(default)]
        error: String,
        /// Matching logins beyond `choices` (under "Other logins…").
        #[serde(default)]
        more: usize,
        /// The fill key shown on the first row ("": none).
        #[serde(default)]
        hint: String,
        /// Locked accounts, one quiet "Unlock <name>…" row each: their
        /// logins can't be matched until then, the open ones' still are.
        #[serde(default)]
        unlock: Vec<LockedAccount>,
        /// "Other logins…" was picked: `choices` holds every match (the
        /// site's other logins too), `all` every login of the open
        /// accounts for the search; the bubble has the keyboard.
        #[serde(default)]
        expanded: bool,
        #[serde(default)]
        all: Vec<ItemRow>,
        /// The learned suggestion (114): "Only <account> here?"; answered
        /// `suggest:yes` or `suggest:no` ("": none).
        #[serde(default)]
        suggest: String,
        /// A login picked from "Other logins…" that is not for this page:
        /// asked before it fills. Answers `cross:<id>`, with "Remember"
        /// `cross_remember:<id>`; `ok` false cancels.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        confirm: Option<Box<CrossFill>>,
        /// The inline unlock with the finger (FV2): None while fingerprint
        /// unlock is off; the service opens `locked` on a match.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finger: Option<Box<Finger>>,
    },
    /// SV1 (115): a sign-in the browser extension caught. `update` names
    /// the login whose password changed ("Update password?"); else a new
    /// login ("Save login?") into one of `accounts` (open ones first;
    /// `locked` those that need an unlock first). Never modal, never the
    /// keyboard. Answers: `save:<account>`, `update`, `never` (this site);
    /// `ok` false: Not now. The password itself never reaches the sheet.
    SaveLogin {
        host: String,
        #[serde(default)]
        username: String,
        /// `<account>:<item id>` of the login to update ("" new).
        #[serde(default)]
        update: String,
        /// The login's name when updating.
        #[serde(default)]
        item: String,
        #[serde(default)]
        accounts: Vec<String>,
        #[serde(default)]
        locked: Vec<String>,
        /// The browser window on the screen (global logical coordinates;
        /// w 0: unknown, the sheet goes to the focused monitor's top right).
        #[serde(default)]
        x: i32,
        #[serde(default)]
        y: i32,
        #[serde(default)]
        w: i32,
        #[serde(default)]
        h: i32,
        /// Seconds until it goes by itself.
        #[serde(default)]
        timeout_s: u32,
        #[serde(default)]
        error: String,
    },
}

/// The bubble's question before a login fills on a page it is not for.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CrossFill {
    /// `<account>:<item id>`.
    pub id: String,
    pub name: String,
    /// The login's own host and the page's ("" while sharing).
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    /// "Remember" is offered: adds the page to the login's URIs.
    #[serde(default)]
    pub remember: bool,
}

/// A locked account the autofill bubble offers to unlock.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LockedAccount {
    pub name: String,
    /// A PIN is set (the inline unlock starts on it).
    #[serde(default)]
    pub pin: bool,
}

/// One passkey to sign in with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PasskeyChoice {
    /// `<account>:<item id>:<credential id>`.
    pub id: String,
    pub account: String,
    /// The item's name ("Microsoft").
    pub item: String,
    /// The passkey's user name and display name.
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub display: String,
}

/// An existing login a new passkey can go on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SaveTarget {
    /// `<account>:<item id>`.
    pub id: String,
    pub account: String,
    pub name: String,
    #[serde(default)]
    pub username: String,
    /// It already holds a passkey for this site (it would be replaced).
    #[serde(default)]
    pub has_passkey: bool,
}

/// The sheets app's answer. `ok` false: cancelled. `choice`: the picked
/// id (passkey, target, `new:<account>`, a login row; for which_login
/// `<row id>|type`, `|password`, `|username`, `|totp`). `secret` +
/// `method`: what was typed (unlock; passkey/save with verify). `remember`:
/// SSH "allow for this session".
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub ok: bool,
    #[serde(default)]
    pub choice: String,
    #[serde(default)]
    pub secret: String,
    #[serde(default)]
    pub method: Method,
    #[serde(default)]
    pub remember: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{ClientMsg, ServerMsg, line};

    #[test]
    fn wire_shapes() {
        let s = line(&ServerMsg::Sheet {
            id: 7,
            sheet: Sheet::Unlock {
                account: "personal".into(),
                email: String::new(),
                server: String::new(),
                pin: true,
                reason: "Spectra launcher".into(),
                error: String::new(),
                finger: None,
            },
        });
        assert!(
            s.starts_with(r#"{"type":"sheet","id":7,"kind":"unlock","account":"personal""#),
            "{s}"
        );
        let back: ServerMsg = serde_json::from_str(&s).unwrap();
        assert!(matches!(back, ServerMsg::Sheet { id: 7, .. }));
        let a: ClientMsg = serde_json::from_str(
            r#"{"type":"sheet_answer","id":7,"ok":true,"secret":"2468","method":"pin"}"#,
        )
        .unwrap();
        assert_eq!(
            a,
            ClientMsg::SheetAnswer {
                id: 7,
                answer: Answer {
                    ok: true,
                    secret: "2468".into(),
                    method: Method::Pin,
                    ..Default::default()
                }
            }
        );
        let p: ServerMsg = serde_json::from_str(
            r#"{"type":"sheet","id":1,"kind":"passkey","rp":"x.org","choices":[{"id":"a:1:c","account":"a","item":"X"}]}"#,
        )
        .unwrap();
        assert!(matches!(
            p,
            ServerMsg::Sheet {
                sheet: Sheet::Passkey { .. },
                ..
            }
        ));
    }
}
