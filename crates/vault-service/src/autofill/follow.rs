//! The bubble follows its window: after a compositor event
//! (`hypr`) and every `POLL` while it shows, the focused window is asked
//! again. Another window focused (a workspace switch, a closed or moved
//! window, another monitor): the bubble hides and comes back when that
//! window has the focus again with the field still focused. Its window's
//! workspace no longer shown: hidden the same way, also while the bubble
//! holds the keyboard (no window focused then). The same
//! window moved: the bubble moves with it. Resized: it hides (the field's
//! place inside is not known without asking the app again).

use std::sync::Arc;
use std::time::Duration;

use spectra_vault_core::config::Show;

use super::bubble::Target;
use super::sheet::View;
use crate::service::Core;

/// How often a showing bubble checks its window (a dragged window sends
/// no event).
pub const POLL: Duration = Duration::from_millis(750);

/// `t` moved with its window to `at` (the field keeps its place inside).
fn moved(t: &Target, at: (i32, i32)) -> Target {
    let (dx, dy) = (at.0 - t.window.at.0, at.1 - t.window.at.1);
    let mut n = t.clone();
    n.window.at = at;
    n.rect.0 += dx;
    n.rect.1 += dy;
    n
}

impl Core {
    /// Whether a bubble shows (the poll runs only then).
    pub fn autofill_showing(&self) -> bool {
        self.autofill.lock().unwrap().shown.is_some()
    }

    /// The windows changed: see the module doc.
    pub async fn autofill_window(self: &Arc<Self>) {
        let (shown, back) = {
            let s = self.autofill.lock().unwrap();
            let back = s
                .last
                .clone()
                .filter(|t| s.away && s.shown.is_none() && s.focus.as_ref() == Some(&t.object));
            (s.shown.clone(), back)
        };
        if shown.is_none() && back.is_none() {
            return;
        }
        let window = self.fill_ports.lock().unwrap().window.clone();
        let address = shown.as_ref().map(|(_, t)| t).or(back.as_ref());
        let address = address
            .map(|t| t.window.address.clone())
            .unwrap_or_default();
        let (win, visible) =
            spectra_rt::spawn_blocking(move || (window.active(), window.visible(&address)))
                .await
                .unwrap_or((None, None));
        if let Some((id, t)) = shown {
            let current =
                |s: &super::bubble::State| s.shown.as_ref().is_some_and(|(i, _)| *i == id);
            // Its window's workspace not shown (switched, a special one open
            // over it): hidden, whoever has the keyboard.
            let here = visible != Some(false);
            let w = match win {
                Some(w) if here && w.address == t.window.address => w,
                // A bubble with the keyboard may leave no window focused.
                None if here && self.autofill.lock().unwrap().sticky => return,
                _ => {
                    let mut s = self.autofill.lock().unwrap();
                    if !current(&s) {
                        return;
                    }
                    s.away = true;
                    drop(s);
                    self.autofill_hide();
                    return;
                }
            };
            if w.size != t.window.size {
                self.autofill_hide();
                return;
            }
            if w.at != t.window.at {
                let keyboard = {
                    let s = self.autofill.lock().unwrap();
                    if !current(&s) {
                        return;
                    }
                    s.keyboard
                };
                self.autofill_show(moved(&t, w.at), keyboard);
            }
            return;
        }
        let Some(t) = back.filter(|_| visible != Some(false)) else {
            return;
        };
        let Some(w) = win.filter(|w| w.address == t.window.address && w.size == t.window.size)
        else {
            return;
        };
        let blocked = {
            let s = self.autofill.lock().unwrap();
            s.quiet() || s.suppresses(&t)
        };
        if self.cfg().autofill.show != Show::Focus || blocked {
            return;
        }
        // Back only onto a field that is still there.
        if !self.autofill_alive(&t.object).await {
            self.autofill_forget(&t.object);
            return;
        }
        self.autofill_show(moved(&t, w.at), false);
    }
}

impl Core {
    /// Another layer opened (the launcher, a panel): it may take the
    /// keyboard, so the bubble goes at once (also one holding the
    /// keyboard) and comes back with the field's next focus.
    pub fn autofill_layer(&self) {
        if self.autofill_showing() {
            self.autofill_hide();
        }
    }

    /// A Spectra layer that holds the keyboard opened or closed: the bubble
    /// hides while any is open (`autofill_show` refuses meanwhile); after
    /// the last closes it comes back only if its field still has the focus.
    pub async fn autofill_grab(self: &Arc<Self>, open: bool) {
        {
            let mut s = self.autofill.lock().unwrap();
            if open {
                s.grabs += 1;
                if s.shown.is_some() {
                    s.away = true;
                }
            } else {
                s.grabs = s.grabs.saturating_sub(1);
            }
        }
        if open {
            self.autofill_hide();
        } else if self.autofill.lock().unwrap().grabs == 0 {
            self.autofill_window().await;
        }
    }

    /// Accounts opened or their logins changed (an unlock in the app, the
    /// keyring at login, a sync): the bubble showing is drawn again, and a
    /// login field that still has the focus gets its bubble now instead of
    /// on the next click.
    pub async fn autofill_recheck(self: &Arc<Self>) {
        let (shown, last) = {
            let s = self.autofill.lock().unwrap();
            if s.unlocking {
                return;
            }
            let last = s
                .last
                .clone()
                .filter(|t| s.shown.is_none() && s.focus.as_ref() == Some(&t.object));
            // Redrawn only where nothing typed in it is lost: the logins
            // without the keyboard, an unlock whose account is open now.
            let redraw = match &s.view {
                View::Logins => !s.keyboard,
                View::Unlock(n) => self.vault.lock().unwrap().is_open(n),
                View::Expanded | View::Confirm(_) => false,
            };
            let shown = s
                .shown
                .clone()
                .filter(|_| redraw)
                .map(|(_, t)| (t, s.keyboard));
            (shown, last)
        };
        if let Some((t, keyboard)) = shown {
            self.autofill_show(t, keyboard);
            return;
        }
        let Some(t) = last else { return };
        let window = self.fill_ports.lock().unwrap().window.clone();
        let win = spectra_rt::spawn_blocking(move || window.active())
            .await
            .ok()
            .flatten();
        let blocked = {
            let s = self.autofill.lock().unwrap();
            s.quiet() || s.suppresses(&t)
        };
        if win.is_some_and(|w| w.address == t.window.address)
            && !blocked
            && self.cfg().autofill.show == Show::Focus
        {
            self.autofill_show(t, false);
        }
    }
}

/// What a recheck follows: the open accounts and the items' revision.
pub fn recheck_key(v: &spectra_vault_core::model::VaultInfo) -> (Vec<String>, u64) {
    let open = v
        .accounts
        .iter()
        .filter(|a| a.status == spectra_vault_core::model::Status::Unlocked)
        .map(|a| a.name.clone())
        .collect();
    (open, v.revision)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autofill::classify::LoginField;
    use crate::autofill::window::Window;

    #[test]
    fn the_field_moves_with_its_window() {
        let t = Target {
            field: LoginField::Password,
            window: Window {
                at: (100, 50),
                ..Default::default()
            },
            host: None,
            url: None,
            rect: (300, 250, 200, 30),
            object: (String::new(), String::new()),
            code_like: false,
            sure: false,
            browser: None,
            at: std::time::Instant::now(),
        };
        let n = moved(&t, (2020, 40));
        assert_eq!(n.rect, (2220, 240, 200, 30));
        assert_eq!(n.window.at, (2020, 40));
    }
}
