//! The service protocol (105): line JSON over the service's Unix socket
//! (`paths::socket`), every message an object with a `type`. See
//! docs/protocol.md, "Vault service". Secrets travel only in `unlock`
//! (client → service) and `revealed` (service → the asking client).

use serde::{Deserialize, Serialize};

use crate::accounts::VaultAccountForm;
use crate::model::{Code, Field, ItemDetail, ItemRow, VaultInfo};
use crate::sheet::{Answer, Sheet};

/// Bumped on any change a peer of another version could misread.
pub const VERSION: u32 = 1;

/// How an `unlock` proves itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    #[default]
    Password,
    Pin,
    /// A finger the service itself saw match (a sheet's answer only;
    /// never an `unlock`: fprintd is asked by the service, not by a client).
    Fingerprint,
}

/// Client → service.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    /// Optional; `client` names it in the log ("shell", "cli").
    Hello {
        #[serde(default)]
        client: String,
        /// Client "browser": the add-on id its host was started for.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        addon: String,
    },
    /// Items for `query`; `app` is the class of the window the search came
    /// from (its items first). Answered with `items` (to this client).
    Search {
        #[serde(default)]
        query: String,
        #[serde(default)]
        app: String,
        #[serde(default)]
        limit: Option<usize>,
    },
    /// Unlocks one account. Answered with `done` / `failed` (op "unlock").
    Unlock {
        account: String,
        secret: String,
        #[serde(default)]
        method: Method,
    },
    /// Locks one account, or all without one. `forget`: also drops the
    /// user keys held for a finger unlock (`[unlock.fingerprint]`).
    Lock {
        #[serde(default)]
        account: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        forget: bool,
    },
    /// The screen lock engaged (from the shell; 093). Locks all when
    /// `[vault.lock] on_screen_lock`.
    ScreenLocked,
    /// The screen is shared now (or not): privacy for rows (010).
    Sharing { on: bool },
    /// Copies a field; cleared after `clear_s` if still ours.
    Copy { id: String, field: Field },
    /// Types a field into `window` (the Hyprland address the request came
    /// from) once it still has the focus after the delay.
    Type {
        id: String,
        field: Field,
        #[serde(default)]
        window: String,
    },
    /// The item without its secrets (answered with `detail`).
    Show { id: String },
    /// One secret field to this client only (an explicit Show).
    Reveal { id: String, field: Field },
    /// Answer to `ssh_ask`.
    SshAnswer {
        id: u64,
        allow: bool,
        #[serde(default)]
        remember: bool,
    },
    /// Sync every unlocked account now.
    Sync,
    /// Adds an account (until spectra-accounts, 106, owns logins). Answered
    /// with `done` (op "login"), `failed`, or `login_needs` (then send it
    /// again with `factor` + `code`, or `device_otp`). `factor` "email" with
    /// no code asks the server to email one.
    Login {
        name: String,
        server: String,
        email: String,
        password: String,
        #[serde(default)]
        factor: Option<String>,
        #[serde(default)]
        code: String,
        #[serde(default)]
        device_otp: String,
    },
    /// Forgets an account: its record, cache, PIN and keyring entry.
    Logout { account: String },
    /// Sets (or with none clears) an open account's PIN.
    Pin {
        account: String,
        #[serde(default)]
        pin: Option<String>,
    },
    /// Fill a login into the focused window (the `spectra:vault_fill`
    /// hotkey, `spectra-vault fill`): the service finds the window and its
    /// field itself, asks with the WL1 sheet, then types or copies.
    /// Answered `done` (op "fill", a note) or `failed`.
    Fill,
    /// An app's sign-in form asks to be filled (VS1, 173): the vault opens
    /// its WL1 sheet searched for `url`'s host and, once confirmed there,
    /// types user name, Tab, password into the focused window, which must be
    /// of `class` (one of `[fill] request_classes`) and belong to the asking
    /// process (the socket peer or its parent). No secret comes back:
    /// answered `done` (op "fill_request", a note) or `failed`.
    FillRequest {
        class: String,
        url: String,
        /// The app's name for the sheet ("Music"); none: from `class`.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        app: String,
    },
    /// An app's sign-in form says which server it signs in to (173): the
    /// autofill takes it as the page of the asking process's window (the
    /// socket peer's, `SO_PEERCRED`) while this connection lasts, only for
    /// a window class of `[fill] request_classes`. "" clears it. No answer.
    FillPage {
        #[serde(default)]
        url: String,
    },
    /// Show the vault's own unlock sheet (VK1) for `account` (none: the
    /// first locked one); the shell never sees the password. Answered
    /// `done` (op "unlock") once unlocked, or `failed` (cancelled).
    UnlockAsk {
        #[serde(default)]
        account: Option<String>,
        #[serde(default)]
        reason: String,
    },
    /// The sheets app's answer to a `sheet` (only from that app).
    SheetAnswer {
        id: u64,
        #[serde(flatten)]
        answer: Answer,
    },
    /// The accounts page (106; each answered `vault_done` to the asker;
    /// what they start shows in `state.vault.signin` / `check`). Those
    /// that carry or ask for the master password or a code (`account_add`,
    /// `account_login`, `account_answer`; also `login`, `pin`) are taken
    /// only from the sheets app (`hello` "sheets") or the CLI ("cli"):
    /// from anyone else `not_allowed`.
    /// Add an account: its sign-in starts (server round trip, second
    /// factor), then it is kept and unlocked.
    AccountAdd {
        #[serde(default)]
        req: String,
        form: VaultAccountForm,
    },
    /// Test a form's server (nothing saved), or an account's.
    AccountTest {
        #[serde(default)]
        req: String,
        #[serde(default)]
        account: Option<String>,
        #[serde(default)]
        form: Option<VaultAccountForm>,
    },
    /// Sign an account in (again): "Sign in needed" (a declared one, or
    /// signed out). Its server and email are the account's.
    AccountLogin {
        #[serde(default)]
        req: String,
        account: String,
        #[serde(default)]
        form: Option<VaultAccountForm>,
    },
    /// An answer to the running sign-in: a `code`, a `secret` for `field`
    /// (`password`), or a `choice` (a second factor, or `send`: email the
    /// code again).
    AccountAnswer {
        #[serde(default)]
        req: String,
        #[serde(default)]
        code: Option<String>,
        #[serde(default)]
        field: Option<String>,
        #[serde(default)]
        secret: Option<String>,
        #[serde(default)]
        choice: Option<String>,
    },
    AccountCancel {
        #[serde(default)]
        req: String,
    },
    /// Signs out: locks it, forgets its keys, cache, PIN and keyring key;
    /// the account stays ("Sign in needed").
    AccountLogout {
        #[serde(default)]
        req: String,
        account: String,
    },
    /// Signs out and removes an account added in the app; a config one:
    /// `in_config`.
    AccountRemove {
        #[serde(default)]
        req: String,
        account: String,
    },
    /// The Passwords app (these from the app only, client
    /// "app", or the CLI): every item of the open accounts with folders
    /// and collections, answered with `library`.
    Library,
    /// Saves an edit or a new item (the server first, then a sync);
    /// answered `item_done`.
    ItemSave {
        #[serde(default)]
        req: String,
        item: crate::library::ItemEdit,
    },
    /// Moves an item to Deleted (Bitwarden's trash), or with `purge`
    /// deletes it for good (only from Deleted).
    ItemDelete {
        #[serde(default)]
        req: String,
        id: String,
        #[serde(default)]
        purge: bool,
    },
    /// Brings an item back from Deleted.
    ItemRestore {
        #[serde(default)]
        req: String,
        id: String,
    },
    /// The item's earlier passwords, answered `history` to this client.
    History { id: String },
    /// A new password, answered `generated` to this client.
    Generate {
        #[serde(default)]
        req: String,
        #[serde(default)]
        options: crate::library::GenOptions,
    },
    /// Opens the Passwords app on its accounts page (`spectra-vault
    /// accounts open`): sent to the app once it connects.
    AccountsOpen,
    /// Turns an account on or off in one app (114): `app` a window class,
    /// "" the other apps; answered `done`/`failed` op `scope`.
    Scope {
        account: String,
        #[serde(default)]
        app: String,
        on: bool,
    },
    /// Forgets an app: its rules and fill counts (op `scope`).
    ScopeForget { app: String },
    /// The answer to "Use only <account> in <app>?" (`yes`: that account
    /// alone there; either way never asked again there; op `scope`).
    ScopeSuggest {
        account: String,
        app: String,
        yes: bool,
    },
    /// The browser extension (115; client "browser" only, and it may send
    /// nothing else): a login field got the focus.
    BrowserFocus {
        #[serde(flatten)]
        field: crate::browser::FieldReport,
    },
    /// That field lost the focus.
    BrowserBlur {
        #[serde(flatten)]
        at: crate::browser::FieldRef,
    },
    /// A sign-in the page submitted (the "Save login?" sheet may follow).
    BrowserSubmit {
        #[serde(flatten)]
        login: crate::browser::Submitted,
    },
    /// The extension's answer to `browser_fill`.
    BrowserFilled {
        req: u64,
        ok: bool,
        #[serde(default)]
        error: String,
    },
    /// Stop the service.
    Quit,
}

impl ClientMsg {
    /// One of the accounts page's requests (106).
    pub fn is_account(&self) -> bool {
        matches!(
            self,
            Self::AccountAdd { .. }
                | Self::AccountTest { .. }
                | Self::AccountLogin { .. }
                | Self::AccountAnswer { .. }
                | Self::AccountCancel { .. }
                | Self::AccountLogout { .. }
                | Self::AccountRemove { .. }
        )
    }

    /// Carries or asks for the master password, a PIN or a code: only the
    /// sheets app and the CLI may send it (the shell never handles them).
    pub fn is_secret(&self) -> bool {
        matches!(
            self,
            Self::AccountAdd { .. }
                | Self::AccountLogin { .. }
                | Self::AccountAnswer { .. }
                | Self::Login { .. }
                | Self::Pin { .. }
                | Self::Reveal { .. }
                | Self::ItemSave { .. }
                | Self::ItemDelete { .. }
                | Self::ItemRestore { .. }
                | Self::History { .. }
                | Self::Generate { .. }
        )
    }
}

impl ClientMsg {
    /// The browser extension's messages: the only ones client "browser"
    /// may send besides `hello`, and only it may send them.
    pub fn is_browser(&self) -> bool {
        matches!(
            self,
            Self::BrowserFocus { .. }
                | Self::BrowserBlur { .. }
                | Self::BrowserSubmit { .. }
                | Self::BrowserFilled { .. }
        )
    }
}

/// Clients that may send [`ClientMsg::is_secret`] messages: the sheets
/// app, the Passwords app and the CLI.
pub fn trusted(client: &str) -> bool {
    matches!(client, "sheets" | "app" | "cli")
}

/// Service → client. Sheets make it large: each message is serialized once
/// and dropped, so it is not boxed.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    Hello {
        version: u32,
        pid: u32,
        #[serde(default)]
        build: String,
    },
    State {
        vault: Box<VaultInfo>,
    },
    Items {
        query: String,
        items: Vec<ItemRow>,
        /// Codes for the rows that have one (empty while private).
        #[serde(default)]
        codes: Vec<(String, Code)>,
    },
    Detail {
        item: Box<ItemDetail>,
    },
    Revealed {
        id: String,
        field: Field,
        value: String,
    },
    /// An operation this client asked for went through (`op`: copy, type,
    /// unlock, lock, sync); `note` is for a toast ("Copied, clears in 30 s").
    Done {
        op: String,
        #[serde(default)]
        note: String,
    },
    Failed {
        op: String,
        error: String,
    },
    /// The SSH agent wants a key to sign; any shell may answer.
    SshAsk {
        id: u64,
        /// The item's name.
        key: String,
        account: String,
        fingerprint: String,
        /// The asking program's process name (from the socket peer).
        program: String,
        /// The remote host key's fingerprint when ssh sent one (session-bind).
        #[serde(default)]
        host_key: String,
    },
    /// The question went away (answered elsewhere, timed out).
    SshGone {
        id: u64,
    },
    /// A login needs a second factor ("authenticator", "email", "yubikey")
    /// or the emailed new-device code.
    LoginNeeds {
        factors: Vec<String>,
        device_otp: bool,
    },
    /// A question for the sheets app (client "sheets" only).
    Sheet {
        id: u64,
        #[serde(flatten)]
        sheet: Sheet,
    },
    /// That question went away (answered, timed out, cancelled).
    SheetGone {
        id: u64,
    },
    /// The answer to an `account_*` request (106): started or done (`ok`),
    /// else why not (`error`: a kind: `not_allowed`, `taken`, `bad_name`,
    /// `bad_url`, `empty`, `not_found`, `in_config`, `busy`, …).
    VaultDone {
        req: String,
        ok: bool,
        #[serde(default)]
        error: Option<String>,
    },
    /// The Passwords app's list.
    Library {
        items: Vec<crate::library::LibraryItem>,
        groups: Vec<crate::library::Group>,
    },
    /// The answer to `item_save` / `item_delete` / `item_restore`: the
    /// item's id (a new one's too), else why not.
    ItemDone {
        req: String,
        ok: bool,
        #[serde(default)]
        id: String,
        #[serde(default)]
        error: Option<String>,
    },
    History {
        id: String,
        entries: Vec<crate::library::HistoryEntry>,
    },
    Generated {
        req: String,
        value: String,
        /// The estimated strength in bits.
        bits: u32,
    },
    /// To the Passwords app: show the accounts page.
    AccountsOpen,
    /// To the Passwords app: show the logins with the search focused (the
    /// fill key's `fallback = "passwords"`).
    SearchOpen,
    /// To the browser extension whose field it is (115): fill it.
    BrowserFill {
        req: u64,
        #[serde(flatten)]
        fill: crate::browser::Fill,
    },
    Bye,
}

pub fn line<T: Serialize>(m: &T) -> String {
    let mut s = serde_json::to_string(m).unwrap_or_default();
    s.push('\n');
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_shapes() {
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"copy","id":"a:1","field":"password"}"#).unwrap();
        assert_eq!(
            m,
            ClientMsg::Copy {
                id: "a:1".into(),
                field: Field::Password
            }
        );
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"unlock","account":"a","secret":"x"}"#).unwrap();
        assert!(matches!(
            m,
            ClientMsg::Unlock {
                method: Method::Password,
                ..
            }
        ));
        assert_eq!(
            serde_json::from_str::<ClientMsg>(r#"{"type":"lock"}"#).unwrap(),
            ClientMsg::Lock {
                account: None,
                forget: false
            }
        );
        assert_eq!(
            serde_json::from_str::<ClientMsg>(r#"{"type":"search","query":"fo"}"#).unwrap(),
            ClientMsg::Search {
                query: "fo".into(),
                app: String::new(),
                limit: None
            }
        );
        assert_eq!(
            line(&ServerMsg::Done {
                op: "copy".into(),
                note: String::new()
            }),
            "{\"type\":\"done\",\"op\":\"copy\",\"note\":\"\"}\n"
        );
        assert_eq!(line(&ServerMsg::Bye), "{\"type\":\"bye\"}\n");
        assert_eq!(
            serde_json::from_str::<ClientMsg>(
                r#"{"type":"scope","account":"work","app":"zen-work","on":true}"#
            )
            .unwrap(),
            ClientMsg::Scope {
                account: "work".into(),
                app: "zen-work".into(),
                on: true
            }
        );
        let m: ClientMsg = serde_json::from_str(
            r#"{"type":"fill_request","class":"spectra-music","url":"https://music.example.org","app":"Music"}"#,
        )
        .unwrap();
        assert!(!m.is_secret());
        assert_eq!(
            m,
            ClientMsg::FillRequest {
                class: "spectra-music".into(),
                url: "https://music.example.org".into(),
                app: "Music".into()
            }
        );
        assert_eq!(
            serde_json::from_str::<ClientMsg>(
                r#"{"type":"fill_page","url":"https://music.example.org"}"#
            )
            .unwrap(),
            ClientMsg::FillPage {
                url: "https://music.example.org".into()
            }
        );
        assert!(serde_json::from_str::<ClientMsg>(r#"{"type":"dance"}"#).is_err());
        let s = line(&ServerMsg::State {
            vault: Box::default(),
        });
        assert!(
            s.starts_with("{\"type\":\"state\",\"vault\":{\"enable\":false"),
            "{s}"
        );
    }

    #[test]
    fn account_messages_and_who_may_send_secrets() {
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"account_answer","req":"7","choice":"email"}"#)
                .unwrap();
        assert!(m.is_account() && m.is_secret());
        assert!(matches!(m, ClientMsg::AccountAnswer { choice: Some(ref c), .. } if c == "email"));
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"account_remove","account":"work"}"#).unwrap();
        assert!(m.is_account() && !m.is_secret());
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"account_test","form":{"server":"bitwarden.eu"}}"#)
                .unwrap();
        assert!(!m.is_secret());
        assert!(
            ClientMsg::Pin {
                account: "a".into(),
                pin: None
            }
            .is_secret()
        );
        assert!(trusted("cli") && trusted("sheets"));
        assert!(!trusted("shell") && !trusted(""));
        assert_eq!(
            line(&ServerMsg::VaultDone {
                req: "7".into(),
                ok: false,
                error: Some("not_allowed".into())
            }),
            "{\"type\":\"vault_done\",\"req\":\"7\",\"ok\":false,\"error\":\"not_allowed\"}\n"
        );
    }
}
