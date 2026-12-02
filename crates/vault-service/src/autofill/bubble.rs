//! The autofill bubble: the watcher's focus events
//! become the `autofill` sheet in the sheets app, under the field. A login
//! field of the focused window with logins for it (its page host or site,
//! else its class): the logins; all accounts locked: the inline unlock;
//! right after a fill in that window, a one-line field: the item's code.
//! Nothing to offer: no bubble. The answer fills: typed into that window
//! after the focus re-check (user name, Tab, password from the user name
//! field; the password alone from a password field; the code).
//! Once answered (a fill, Esc, another way) it stays closed for that
//! window and page until the user moves the focus to another field (or
//! away and back); focus moves while (and 1 s after) the vault types are
//! its own and never open it. The fill key always opens it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use spectra_vault_core::config::{Show, Totp};
use spectra_vault_core::sheet::{Answer, Sheet};

use super::atspi::watch::Event;
use super::classify::LoginField;
use super::direct::Filled;
use super::log;
use super::sheet::{View, asks_unlock};
use super::window::Window;
use crate::secret::Secret;
use crate::service::Core;
use crate::service::sheets::WAIT;

/// A blur hides the bubble after this, unless another field took the focus.
const BLUR: Duration = Duration::from_millis(250);
/// Focus changes this long after the vault typed are still its own.
pub const QUIET: Duration = Duration::from_secs(1);

/// The field a bubble is (or would be) for.
#[derive(Clone, Debug)]
pub struct Target {
    pub field: LoginField,
    pub window: Window,
    pub host: Option<String>,
    /// The page's address without query and fragment (the URI rules).
    pub url: Option<String>,
    /// x, y, w, h in global logical coordinates.
    pub rect: (i32, i32, i32, i32),
    pub object: (String, String),
    /// A one-time-code field by its name or attributes (`classify::code_like`).
    pub code_like: bool,
    /// A login field for certain in the page it is on (the extension's
    /// report for the top page, or a password field): `[autofill] others`
    /// may offer the search there without a login for the page.
    pub sure: bool,
    /// The browser extension's field (115): kind, origin and the fill.
    pub browser: Option<crate::browser::Target>,
    pub at: Instant,
}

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

/// Where the field is on the screen: the window's place plus the field's
/// window coordinates. None when the app gave no size.
pub fn field_rect(w: &Window, ext: (i32, i32, i32, i32)) -> Option<(i32, i32, i32, i32)> {
    let (x, y, fw, fh) = ext;
    if fw <= 0 || fh <= 0 {
        return None;
    }
    Some((w.at.0 + x, w.at.1 + y, fw, fh))
}

/// While the vault types (`Core::autofill_typing`).
pub(crate) struct Typing<'a>(&'a std::sync::Mutex<State>);

impl Drop for Typing<'_> {
    fn drop(&mut self) {
        if let Ok(mut s) = self.0.lock() {
            s.quiet_until = Some(Instant::now() + QUIET);
        }
    }
}

enum Next {
    Done,
    Again(Box<Sheet>),
}

impl Core {
    /// One watcher event (the autofill task runs this).
    pub async fn autofill_event(self: &Arc<Self>, ev: Event) {
        let generation = {
            let mut s = self.autofill.lock().unwrap();
            s.generation += 1;
            s.generation
        };
        match ev {
            Event::Blur(object) => {
                {
                    let mut s = self.autofill.lock().unwrap();
                    if s.focus.as_ref() == Some(&object) {
                        s.focus = None;
                    }
                }
                let me = self.clone();
                spectra_rt::spawn(async move {
                    spectra_rt::time::sleep(BLUR).await;
                    let hide = {
                        let s = me.autofill.lock().unwrap();
                        s.generation == generation
                            && !s.sticky
                            && s.shown.as_ref().is_some_and(|(_, t)| t.object == object)
                    };
                    if hide {
                        me.autofill_hide();
                    }
                });
            }
            Event::Focus(f) => {
                let (moved, quiet) = {
                    let mut s = self.autofill.lock().unwrap();
                    s.away = false;
                    s.pending = None;
                    let moved = s.focus.as_ref() != Some(&f.object);
                    s.focus = Some(f.object.clone());
                    (moved, s.quiet())
                };
                match self.autofill_target(&f).await {
                    Ok(t) => self.autofill_focus(t, moved, quiet),
                    Err(miss) => {
                        if let Some(why) = miss.why {
                            log::line(format_args!("no bubble at a login field: {why}"));
                        }
                        if !self.autofill.lock().unwrap().sticky {
                            self.autofill_hide();
                        }
                        if let Some(again) = miss.again {
                            self.autofill_pending(*f, moved, again);
                        }
                    }
                }
            }
        }
    }

    /// A login field got the focus: the bubble, the code typed, or nothing
    /// (said in the log, except for the vault's own typing).
    pub(super) fn autofill_focus(self: &Arc<Self>, t: Target, moved: bool, quiet: bool) {
        // The code step comes on a new page, often right after the typed Enter.
        let code = t.field == LoginField::Code;
        let (show, suppressed) = {
            let mut s = self.autofill.lock().unwrap();
            s.last = Some(t.clone());
            if s.suppresses(&t) && moved && (!quiet || code) {
                s.suppressed = None;
            }
            ((!quiet || code) && !s.suppresses(&t), s.suppresses(&t))
        };
        let what = log::field(&t);
        if !show {
            if suppressed && !quiet {
                log::line(format_args!(
                    "{what}: no bubble: answered here, again once the focus moves to another field"
                ));
            }
            return;
        }
        let cfg = self.cfg().autofill;
        // `[autofill] totp = "auto"`: a code field types the code by itself
        // and never shows the bubble (one that doesn't look like a code
        // field gets nothing; the fill key still types the code there).
        let auto = code && cfg.totp == Totp::Auto;
        if auto && t.code_like {
            log::line(format_args!("{what}: the code step types the code"));
            let me = self.clone();
            spectra_rt::spawn(async move {
                if let Err(e) = me.autofill_code(&t).await {
                    eprintln!("vault: autofill: {e:#}");
                }
            });
        } else if auto {
            log::line(format_args!(
                "{what}: the code step: not a code field by its name, nothing typed (the fill key types the code)"
            ));
        } else if cfg.show == Show::Focus {
            self.autofill_show(t, false);
        }
    }

    /// The vault types until the guard drops: the focus moves it causes
    /// (Tab), until `QUIET` after, are its own and open no bubble.
    pub(crate) fn autofill_typing(&self) -> Typing<'_> {
        self.autofill.lock().unwrap().quiet_until =
            Some(Instant::now() + Duration::from_secs(3600));
        Typing(&self.autofill)
    }

    /// Shows (or replaces) the bubble for `t`; a new field starts on its
    /// logins, the same one keeps what it showed (moved with its window).
    /// Never while a Spectra layer holds the keyboard: mapping a layer then
    /// can hand the keyboard back to the app; it comes back when the layer
    /// closes, if the field still has the focus (`autofill_grab`).
    pub fn autofill_show(self: &Arc<Self>, t: Target, keyboard: bool) {
        self.autofill_show_in(t, keyboard, None);
    }

    /// `autofill_show`, opened in `start` (the fill key's search) instead
    /// of what it showed.
    pub(super) fn autofill_show_in(
        self: &Arc<Self>,
        t: Target,
        keyboard: bool,
        start: Option<View>,
    ) {
        let fresh = self
            .autofill
            .lock()
            .unwrap()
            .shown
            .as_ref()
            .is_none_or(|(_, o)| o.object != t.object);
        if fresh {
            let suggest = self
                .scope_suggestion(&t.window.class)
                .map(|a| (t.object.clone(), a));
            self.autofill.lock().unwrap().suggest = suggest;
        }
        let view = {
            let mut s = self.autofill.lock().unwrap();
            if s.grabs > 0 {
                s.away = true;
                drop(s);
                if fresh {
                    log::line(format_args!(
                        "{}: no bubble while a Spectra layer has the keyboard",
                        log::field(&t)
                    ));
                }
                self.autofill_hide();
                return;
            }
            if let Some(v) = start {
                s.view = v;
            } else if s.shown.as_ref().is_none_or(|(_, o)| o.object != t.object) {
                s.view = View::Logins;
            }
            s.view.clone()
        };
        let keyboard = keyboard || view != View::Logins;
        let Some(sheet) = self.autofill_sheet(&t, keyboard, &view, String::new()) else {
            if fresh {
                log::line(format_args!(
                    "{}: no bubble: nothing to offer ({})",
                    log::field(&t),
                    self.autofill_accounts_here(&t.window.class)
                ));
            }
            self.autofill_hide();
            return;
        };
        if fresh {
            log::line(format_args!(
                "{}: bubble: {}",
                log::field(&t),
                log::offers(&sheet)
            ));
        }
        // Offered once per app, whatever comes of it.
        if fresh && let Sheet::Autofill { suggest, .. } = &sheet {
            if suggest.is_empty() {
                self.autofill.lock().unwrap().suggest = None;
            } else {
                self.scope_answered(&t.window.class, suggest, false);
            }
        }
        let id = self.sheet_id();
        self.autofill_mark(&sheet, keyboard);
        let old = {
            let mut s = self.autofill.lock().unwrap();
            s.away = false;
            s.shown.replace((id, t.clone()))
        };
        if let Some((old, _)) = old {
            self.sheet_done(old);
        }
        self.autofill_watchdog(id, &t);
        let me = self.clone();
        spectra_rt::spawn(async move {
            let mut sheet = sheet;
            while let Some(a) = me.ask_sheet(id, sheet, WAIT).await {
                match me.autofill_answer(&t, a).await {
                    Next::Done => break,
                    Next::Again(s) => sheet = *s,
                }
            }
            // Whatever ended it (an answer, the wait, a hide), the sheet
            // goes: no bubble outlives its ask.
            if me.autofill_current(id) {
                me.autofill_hide();
            }
            me.sheet_done(id);
        });
    }

    /// What the bubble now showing holds on to: the keyboard, an unlock.
    fn autofill_mark(&self, sheet: &Sheet, keyboard: bool) {
        let mut s = self.autofill.lock().unwrap();
        s.keyboard = keyboard;
        s.sticky = keyboard || asks_unlock(sheet);
        if !asks_unlock(sheet) && matches!(s.view, View::Unlock(_)) {
            s.view = View::Logins;
        }
    }

    pub(super) fn autofill_current(&self, id: u64) -> bool {
        self.autofill
            .lock()
            .unwrap()
            .shown
            .as_ref()
            .is_some_and(|(i, _)| *i == id)
    }

    pub fn autofill_hide(&self) {
        let shown = {
            let mut s = self.autofill.lock().unwrap();
            s.sticky = false;
            s.view = View::Logins;
            s.shown.take()
        };
        if let Some((id, _)) = shown {
            self.sheet_done(id);
        }
    }

    /// The bubble again in `view` (an answer that keeps it open).
    fn autofill_again(&self, t: &Target, view: View, error: String) -> Next {
        self.autofill.lock().unwrap().view = view.clone();
        match self.autofill_sheet(t, true, &view, error) {
            Some(s) => {
                self.autofill_mark(&s, true);
                Next::Again(Box::new(s))
            }
            None => Next::Done,
        }
    }

    /// "Use only X here" or "Not here": the line goes, the bubble stays as
    /// it was (the keyboard too), its logins now by the new rule.
    fn autofill_suggest_answer(&self, t: &Target, yes: bool) -> Next {
        let (taken, keyboard, view) = {
            let mut s = self.autofill.lock().unwrap();
            (s.suggest.take(), s.keyboard, s.view.clone())
        };
        if yes && let Some((_, account)) = taken {
            self.scope_answered(&t.window.class, &account, true);
        }
        match self.autofill_sheet(t, keyboard, &view, String::new()) {
            Some(s) => {
                self.autofill_mark(&s, keyboard);
                Next::Again(Box::new(s))
            }
            None => Next::Done,
        }
    }

    async fn autofill_answer(self: &Arc<Self>, t: &Target, a: Answer) -> Next {
        let stays = ["unlock:", "ask_unlock:", "other", "suggest:"]
            .iter()
            .any(|p| a.choice.starts_with(p));
        // A login not for this page: asked first (`cross`).
        let ask =
            a.ok.then(|| self.cross_pick(t, &a.choice).map(String::from))
                .flatten();
        if (!stays && ask.is_none()) || !a.ok {
            self.autofill.lock().unwrap().suppress(t);
        }
        if !a.ok {
            return Next::Done;
        }
        if let Some(id) = ask {
            return self.autofill_again(t, View::Confirm(id), String::new());
        }
        if super::cross::parse(&a.choice).is_some() {
            self.cross_answer(t, &a.choice).await;
            return Next::Done;
        }
        if let Some(yes) = a.choice.strip_prefix("suggest:") {
            return self.autofill_suggest_answer(t, yes == "yes");
        }
        if let Some(account) = a.choice.strip_prefix("ask_unlock:") {
            return self.autofill_again(t, View::Unlock(account.into()), String::new());
        }
        if let Some(account) = a.choice.strip_prefix("unlock:") {
            let account = account.to_string();
            // Not redrawn by the unlock's own recheck (`autofill_recheck`).
            self.autofill.lock().unwrap().unlocking = true;
            let r = self
                .unlock(&account, Secret::text(a.secret), a.method)
                .await;
            self.autofill.lock().unwrap().unlocking = false;
            let error = r.err().map(|e| format!("{e:#}")).unwrap_or_default();
            let view = if error.is_empty() {
                let me = self.clone();
                let name = account.clone();
                spectra_rt::spawn(async move { me.sync(&name).await });
                View::Logins
            } else {
                View::Unlock(account)
            };
            return self.autofill_again(t, view, error);
        }
        match a.choice.as_str() {
            // Expanded in place: every match and the search (the bubble
            // takes the keyboard for it).
            "other" => return self.autofill_again(t, View::Expanded, String::new()),
            "app" => {
                self.autofill_hide();
                spectra_rt::spawn_blocking(|| {
                    let _ = crate::cli::app_open();
                });
                return Next::Done;
            }
            _ => {}
        }
        let r = self.autofill_fill(t, &a.choice, false).await;
        if let Err(e) = r {
            eprintln!("vault: autofill: {e:#}");
        }
        Next::Done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects() {
        let w = Window {
            at: (1920, 40),
            size: (1200, 900),
            ..Default::default()
        };
        assert_eq!(
            field_rect(&w, (100, 200, 300, 36)),
            Some((2020, 240, 300, 36))
        );
        assert_eq!(field_rect(&w, (0, 0, 0, 0)), None, "no size: no place");
    }
}
