//! Port `FieldProbe`: what has the keyboard inside the focused app, where
//! the app tells (AT-SPI). Only the field's kind and a web page's host are
//! kept: never the field's text, a page's path or query, or any title.

use std::future::Future;
use std::pin::Pin;

/// The focused field's kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldKind {
    /// A password field ("password text").
    Password,
    /// A one-line text field (a user name, an email).
    Text,
    /// Something else has the focus (a button, a document).
    Other,
    /// The app did not say (no accessibility, timed out, off).
    #[default]
    Unknown,
}

/// What the probe found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Focused {
    pub kind: FieldKind,
    /// The page's host (`login.example.org`) when the field is in a web
    /// page that says its address (Firefox, Chromium with accessibility).
    pub host: Option<String>,
    /// The page's address without query and fragment (the URI rules).
    pub url: Option<String>,
}

impl Focused {
    pub fn password(&self) -> bool {
        self.kind == FieldKind::Password
    }
}

pub type ProbeFuture<'a> = Pin<Box<dyn Future<Output = Focused> + Send + 'a>>;
pub type AliveFuture<'a> = Pin<Box<dyn Future<Output = Option<bool>> + Send + 'a>>;
pub type ExtentsFuture<'a> =
    Pin<Box<dyn Future<Output = Option<(i32, i32, i32, i32)>> + Send + 'a>>;

/// Reads the focused field of the app with process id `pid` (the focused
/// window's). Never fails: anything it can't tell is `Unknown`, and it
/// gives up quickly (the user is waiting on a hotkey).
pub trait FieldProbe: Send + Sync {
    fn focused(&self, pid: u32) -> ProbeFuture<'_>;
    /// Whether the object (bus name, path) still exists and is not
    /// defunct: one call, asked only while a bubble shows. None: can't
    /// tell (the bubble then goes all the same).
    fn alive(&self, _object: &(String, String)) -> AliveFuture<'_> {
        Box::pin(async { None })
    }
    /// Whether the object still has the focus inside its app (whatever
    /// has the keyboard now); Some(false) also when it is gone. None:
    /// can't tell.
    fn holds_focus(&self, _object: &(String, String)) -> AliveFuture<'_> {
        Box::pin(async { None })
    }
    /// The object's place in its window now (x, y, w, h); None: can't
    /// tell. Asked only while a focused field waits for its size.
    fn extents(&self, _object: &(String, String)) -> ExtentsFuture<'_> {
        Box::pin(async { None })
    }
}

/// No probe (`[vault.fill] atspi = false`, tests).
pub struct NoFields;

impl FieldProbe for NoFields {
    fn focused(&self, _pid: u32) -> ProbeFuture<'_> {
        Box::pin(async { Focused::default() })
    }
}

/// A fixed answer (tests); every field lives.
pub struct FixedField(pub Focused);

impl FieldProbe for FixedField {
    fn focused(&self, _pid: u32) -> ProbeFuture<'_> {
        let f = self.0.clone();
        Box::pin(async move { f })
    }
    fn alive(&self, _object: &(String, String)) -> AliveFuture<'_> {
        Box::pin(async { Some(true) })
    }
}
