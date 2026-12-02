//! The Passwords app's wire types: the whole list
//! of the open accounts (deleted items too, for Deleted), folders and
//! collections, an item's facts beyond its row, edits, password history
//! and the generator. Secrets only in `ItemEdit` (app → service),
//! `HistoryEntry` and `Generated` (service → the asking app).

use serde::{Deserialize, Serialize};

use crate::model::{ItemKind, ItemRow};

/// An item in the app's list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct LibraryItem {
    #[serde(flatten)]
    pub row: ItemRow,
    /// `<account>:<folder id>`, or empty (no folder).
    #[serde(default)]
    pub folder: String,
    /// `<account>:<collection id>` each (organisation items).
    #[serde(default)]
    pub collections: Vec<String>,
    /// In Bitwarden's trash (Deleted).
    #[serde(default)]
    pub deleted: bool,
    /// Its passkeys.
    #[serde(default)]
    pub passkeys: u32,
    /// Security warnings, worked out in the service (no network).
    #[serde(default)]
    pub weak: bool,
    #[serde(default)]
    pub reused: bool,
    /// RFC 3339 of the last change (sorting "recently changed").
    #[serde(default)]
    pub revised: String,
}

/// A folder or a collection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Group {
    /// `<account>:<id>`.
    pub id: String,
    pub account: String,
    pub name: String,
    /// "folder" | "collection".
    pub kind: String,
}

/// A website or app an item fills on: the URI and Bitwarden's match rule
/// (`None` the account default (base domain), 0 base domain, 1 host,
/// 2 starts with, 3 exact, 4 regular expression, 5 never).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Link {
    pub uri: String,
    #[serde(default, rename = "match")]
    pub rule: Option<u8>,
}

/// A passkey as the detail shows it (no key).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PasskeyFact {
    pub rp_id: String,
    pub user_name: String,
    /// RFC 3339.
    pub created: String,
}

/// An edit or a new item (from the app only). Every `Option` left out
/// keeps what the item has; `password`, `totp` and `notes` set to ""
/// clear it. A new item (`id` none) goes into `account`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct ItemEdit {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub kind: ItemKind,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub totp: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub links: Option<Vec<Link>>,
    /// `<account>:<folder id>` or "" (none).
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub favorite: Option<bool>,
}

/// One earlier password.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct HistoryEntry {
    /// RFC 3339: when it stopped being the password.
    pub date: String,
    pub password: String,
}

/// What the generator makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GenKind {
    /// Words from the EFF long list with a separator.
    #[default]
    Words,
    Characters,
    Pin,
}

/// The generator's settings (PD1's popover).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GenOptions {
    pub kind: GenKind,
    /// Words (3-20), characters (8-128) or digits (4-32).
    pub length: u32,
    /// Words: one word capitalised.
    pub capitalize: bool,
    /// Words: a digit added to one word; characters: digits in the mix.
    pub number: bool,
    /// Characters: symbols in the mix.
    pub symbols: bool,
    /// Words: between them.
    pub separator: String,
}

impl Default for GenOptions {
    fn default() -> Self {
        Self {
            kind: GenKind::Words,
            length: 5,
            capitalize: true,
            number: true,
            symbols: true,
            separator: "-".into(),
        }
    }
}
