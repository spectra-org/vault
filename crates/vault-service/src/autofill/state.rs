//! The bubble's state in `Core::autofill`: what shows, for which field,
//! what it holds on to and what keeps it closed.

use std::time::Instant;

use super::bubble::Target;
use super::direct::Filled;
use super::sheet::View;

#[derive(Default)]
pub struct State {
    /// The bubble showing: its sheet id and target.
    pub shown: Option<(u64, Target)>,
    /// The bubble showing has the keyboard (the fill key).
    pub keyboard: bool,
    /// The last login field that had the focus (the fill key uses it).
    pub last: Option<Target>,
    /// The last fill (the code step).
    pub filled: Option<Filled>,
    /// Bumped by every event (a blur's delayed hide checks it).
    pub generation: u64,
    /// The bubble showing has the keyboard or asks for an unlock: only an
    /// answer, Esc or another login field ends it (its own fields and the
    /// app's blur do not).
    pub sticky: bool,
    /// Answered here: (window address, page host); no bubble on focus
    /// until the focus moves to another object.
    pub suppressed: Option<(String, Option<String>)>,
    /// What the bubble shows besides the logins (expanded, an unlock).
    pub view: View,
    /// The bubble's own unlock runs (its answer draws the next sheet).
    pub unlocking: bool,
    /// The vault types until then: focus moves are its own.
    pub quiet_until: Option<Instant>,
    /// The object with the focus now (any app; None after its blur).
    pub focus: Option<(String, String)>,
    /// The bubble was hidden because its window lost the focus or was
    /// hidden: it comes back with the window (`follow`).
    pub away: bool,
    /// Spectra layers holding the keyboard now (`hypr::Change::Grab`):
    /// while any is open no bubble shows.
    pub grabs: u32,
    /// The bubble's one-time "Only <account> here?" (114): its field
    /// object and the account.
    pub suggest: Option<((String, String), String)>,
    /// The fill key as bound in Hyprland (`binds`), for the hint.
    pub bound_key: Option<String>,
    /// The focused field waiting to be tried again (`pending`): its try's
    /// number and object.
    pub pending: Option<(u64, (String, String))>,
    /// Numbers the waits (`pending`).
    pub pending_seq: u64,
}

impl State {
    pub(super) fn quiet(&self) -> bool {
        self.quiet_until.is_some_and(|q| Instant::now() < q)
    }

    pub(super) fn suppresses(&self, t: &Target) -> bool {
        self.suppressed
            .as_ref()
            .is_some_and(|(a, h)| *a == t.window.address && *h == t.host)
    }

    /// No bubble for `t` after an answer there.
    pub fn suppress(&mut self, t: &Target) {
        self.suppressed = Some((t.window.address.clone(), t.host.clone()));
    }
}
