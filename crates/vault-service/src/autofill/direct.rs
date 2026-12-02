//! Filling without asking (105, the fill key like Bitwarden's
//! Ctrl+Shift+L): `spectra:passwords_fill` on a login field fills the one
//! clearly best login straight away (user name, Tab, password; Enter with
//! `[autofill] submit`), on a code field the code; only several equal
//! matches (or a locked vault) open the bubble, with the keyboard on its
//! first row. After a fill of a login with a TOTP, `[autofill] totp`
//! decides the code: typed into the next code field of that page by itself
//! (`auto`), offered there in the bubble, copied now, or nothing.
//! Every fill types only into the field it was for: the focus (AT-SPI) is
//! checked first, the window before every part (`typer::type_into`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail};
use spectra_vault_core::config::Totp;
use spectra_vault_core::model::Field;
use spectra_vault_core::sheet::Sheet;

use super::bubble::Target;
use super::classify::LoginField;
use super::log;
use super::matching;
use super::rules::Page;
use super::sheet::View;
use crate::output::mods::Held;
use crate::service::Core;

/// How long a fill waits for its field to have the focus again.
const REFOCUS: Duration = Duration::from_millis(1500);

/// The last fill, for the code step.
#[derive(Clone, Debug)]
pub struct Filled {
    pub window: String,
    pub host: Option<String>,
    pub item: String,
    pub at: Instant,
}

impl Filled {
    /// The code step is open for a field of `window` on `host` (`within`
    /// after the fill; another host than the login's: no).
    pub fn opens(&self, window: &str, host: Option<&str>, within: Duration) -> bool {
        self.window == window
            && self.at.elapsed() < within
            && match (self.host.as_deref(), host) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            }
    }
}

impl Core {
    /// The fill key (`spectra:passwords_fill`) on the login field that has
    /// the focus now: see the module doc. False: no such field (the caller
    /// asks with WL1 instead).
    pub async fn autofill_key(self: &Arc<Self>) -> bool {
        let (last, grabbed, focus) = {
            let s = self.autofill.lock().unwrap();
            (s.last.clone(), s.grabs > 0, s.focus.clone())
        };
        // A Spectra layer has the keyboard: typing would go into it.
        if grabbed {
            log::line(format_args!(
                "fill key: a Spectra layer has the keyboard, nothing"
            ));
            return true;
        }
        let Some(t) = last else {
            log::line(format_args!(
                "fill key: no login field had the focus, the Fill sheet decides"
            ));
            return false;
        };
        // The app's focus moved on to something that made no target (a
        // field the extension did not report, another tab): the last field
        // is stale unless it still has the focus (qutebrowser announces
        // its view), and the Fill sheet is for here.
        if focus.is_some_and(|(bus, path)| bus == t.object.0 && path != t.object.1) {
            let probe = self.fill_ports.lock().unwrap().field.clone();
            if probe.holds_focus(&t.object).await != Some(true) {
                log::line(format_args!(
                    "fill key: the focus moved on from the last login field, the Fill sheet decides"
                ));
                return false;
            }
        }
        let window = self.fill_ports.lock().unwrap().window.clone();
        let now = spectra_rt::spawn_blocking(move || window.active())
            .await
            .ok()
            .flatten();
        if now.is_none_or(|w| w.address != t.window.address) {
            log::line(format_args!(
                "fill key: another window has the focus now, the Fill sheet decides"
            ));
            return false;
        }
        let best = (t.field != LoginField::Code)
            .then(|| self.autofill_best(&t))
            .flatten();
        if t.field == LoginField::Code || best.is_some() {
            log::line(format_args!(
                "fill key: {}: {}",
                log::field(&t),
                if best.is_some() {
                    "the one clear match, filled"
                } else {
                    "the code"
                }
            ));
            self.autofill_hide();
            let r = match best {
                Some(id) => self.autofill_fill(&t, &format!("{id}|fill"), false).await,
                None => self.autofill_code(&t).await,
            };
            match r {
                // The fill key still held: typing now would fire its binds.
                Err(e) if e.is::<Held>() => return self.autofill_key_bubble(t),
                Err(e) => eprintln!("vault: autofill: {e:#}"),
                Ok(()) => {}
            }
            return true;
        }
        self.autofill_key_bubble(t)
    }

    /// The bubble with the keyboard at `t` (false: nothing to show). No
    /// login of its own but others to search (`[autofill] others`): the
    /// search at once.
    fn autofill_key_bubble(self: &Arc<Self>, t: Target) -> bool {
        let Some(sheet) = self.autofill_sheet(&t, true, &View::Logins, String::new()) else {
            log::line(format_args!(
                "fill key: {}: nothing to offer ({}), the Fill sheet decides",
                log::field(&t),
                self.autofill_accounts_here(&t.window.class)
            ));
            return false;
        };
        let search = matches!(
            &sheet,
            Sheet::Autofill { choices, unlock, locked, more, .. }
                if choices.is_empty() && unlock.is_empty() && locked.is_empty() && *more > 0
        );
        self.autofill.lock().unwrap().suppressed = None;
        self.autofill_show_in(t, true, search.then_some(View::Expanded));
        true
    }

    /// The one clearly best login for `t` (None: none, or several equal).
    fn autofill_best(&self, t: &Target) -> Option<String> {
        let cfg = self.cfg();
        let target = matching::Target {
            class: &t.window.class,
            page: t.host.as_deref().map(|host| Page {
                host,
                url: t.url.as_deref(),
            }),
            default: cfg.autofill.default_match,
        };
        self.vault.lock().unwrap().autofill_best(target)
    }

    /// The last focus event was another object's, yet `t`'s field may still
    /// have the focus in its app: a bubble with the keyboard (its search)
    /// sends focus events of its own, and an app given the keyboard back
    /// may announce its view instead of the field (qutebrowser). Asked of
    /// the app itself, for up to `REFOCUS`. Err: what was seen last, for
    /// the log (no names or titles).
    async fn autofill_still_focused(&self, t: &Target) -> Result<(), String> {
        let probe = self.fill_ports.lock().unwrap().field.clone();
        let until = Instant::now() + REFOCUS;
        loop {
            let focus = self.autofill.lock().unwrap().focus.clone();
            if focus.as_ref() == Some(&t.object) {
                return Ok(());
            }
            let held = probe.holds_focus(&t.object).await;
            if held == Some(true) {
                return Ok(());
            }
            if Instant::now() >= until {
                let last = match focus {
                    None => "nothing",
                    Some((bus, _)) if bus == t.object.0 => "another object of the app",
                    Some(_) => "another app",
                };
                let field = match held {
                    Some(_) => "not focused or gone",
                    None => "no answer",
                };
                return Err(format!(
                    "after {REFOCUS:?} the last focus: {last}; the field: {field}"
                ));
            }
            spectra_rt::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Types the code of the login just filled into `t`.
    pub(super) async fn autofill_code(self: &Arc<Self>, t: &Target) -> anyhow::Result<()> {
        let item = self
            .autofill
            .lock()
            .unwrap()
            .filled
            .as_ref()
            .map(|f| f.item.clone())
            .ok_or_else(|| anyhow!("no fill to take the code from"))?;
        self.autofill_fill(t, &format!("{item}|code"), true).await
    }

    /// Fills `choice` (`<item>|fill` or `<item>|code`) into `t`'s field;
    /// `cross`: the user said yes to a login not for the page (`cross`),
    /// or the code of the login just filled there.
    pub(super) async fn autofill_fill(
        self: &Arc<Self>,
        t: &Target,
        choice: &str,
        cross: bool,
    ) -> anyhow::Result<()> {
        let (item, what) = choice
            .rsplit_once('|')
            .ok_or_else(|| anyhow!("an answer it can't read"))?;
        self.autofill_hide();
        // From the pick on, the field's own return (the keyboard back from
        // the bubble) opens no bubble again: on Hyprland a layer mapped
        // under the pointer then can take the keyboard from the app.
        let _quiet = self.autofill_typing();
        let (has_user, has_totp) = self
            .vault
            .lock()
            .unwrap()
            .item(item)
            .map(|(_, i)| (!i.username.is_empty(), i.totp.is_some()))
            .unwrap_or_default();
        let field = match what {
            "code" => Field::Totp,
            "fill" if t.field == LoginField::Username && has_user => Field::Login,
            "fill" => Field::Password,
            _ => bail!("an answer it can't read"),
        };
        // Only into the field it was for (None: the bubble had the
        // keyboard; the app gets it back with the field).
        let elsewhere = {
            let s = self.autofill.lock().unwrap();
            s.focus.as_ref().is_some_and(|f| *f != t.object)
        };
        if elsewhere && let Err(why) = self.autofill_still_focused(t).await {
            bail!(
                "another field has the focus in {} ({why}): nothing typed",
                t.window.class
            );
        }
        let step = {
            let mut s = self.autofill.lock().unwrap();
            s.suppress(t);
            // A code fill uses the code step up as it starts: no other
            // field opens it while the code is typed; a failed one gives
            // it back (the key can try again).
            if field == Field::Totp {
                s.filled.take()
            } else {
                None
            }
        };
        let submit = self.cfg().autofill.submit && field != Field::Totp;
        // A browser with the extension fills by DOM, never by keys (115).
        let late = self.late_report(t);
        let (typed, how) = match t.browser.as_ref().or(late.as_ref()) {
            Some(b) => (
                self.browser_fill(b, &t.window.address, item, field, submit, cross)
                    .await,
                "in the page",
            ),
            // qutebrowser with its bridge fills by DOM too (its modes
            // would take a typed Tab); without one: typed.
            None => match self.page_fill(t, item, field, submit, cross).await {
                Some(r) => (r, "through the page bridge"),
                None => (
                    self.type_into(item, field, t.window.address.clone(), submit)
                        .await,
                    "typed",
                ),
            },
        };
        if let Err(e) = typed {
            if let Some(f) = step {
                self.autofill.lock().unwrap().filled.get_or_insert(f);
            }
            return Err(e);
        }
        let done = if what == "code" {
            "the code"
        } else {
            "the login"
        };
        log::line(format_args!("{}: filled {done}, {how}", log::field(t)));
        if what == "fill" {
            self.fill_recorded(&t.window.class, item);
            self.autofill_after_fill(&t.window, t.host.clone(), item, has_totp)
                .await;
        } else {
            self.autofill.lock().unwrap().filled = None;
        }
        Ok(())
    }

    /// After a login was filled into `window`: its code by `[autofill]
    /// totp` (the code step for the next code field of that page, the
    /// clipboard), said in the log.
    pub(crate) async fn autofill_after_fill(
        self: &Arc<Self>,
        window: &super::window::Window,
        host: Option<String>,
        item: &str,
        has_totp: bool,
    ) {
        let cfg = self.cfg().autofill;
        let step = has_totp && matches!(cfg.totp, Totp::Auto | Totp::Bubble) && cfg.code_s > 0;
        self.autofill.lock().unwrap().filled = step.then(|| Filled {
            window: window.address.clone(),
            host,
            item: item.to_string(),
            at: Instant::now(),
        });
        if !has_totp {
            return;
        }
        let copy = matches!(cfg.totp, Totp::Auto | Totp::Clipboard);
        let copied = if copy {
            match self.copy(item, Field::Totp).await {
                Ok(_) => "copied",
                Err(e) => {
                    eprintln!("vault: autofill: the code not copied: {e:#}");
                    "not copied"
                }
            }
        } else {
            "not copied"
        };
        let next = match cfg.totp {
            Totp::Auto if step => {
                format!(", typed into the next code field within {} s", cfg.code_s)
            }
            Totp::Bubble if step => {
                format!(", offered on the next code field within {} s", cfg.code_s)
            }
            _ => String::new(),
        };
        log::line(format_args!(
            "{}: the login's code: {copied}{next}",
            window.class
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_step_stays_on_its_page() {
        let f = Filled {
            window: "0xabc".into(),
            host: Some("login.example.org".into()),
            item: "p:1".into(),
            at: Instant::now(),
        };
        let m = Duration::from_secs(120);
        assert!(f.opens("0xabc", Some("login.example.org"), m));
        assert!(f.opens("0xabc", None, m), "an app without a host");
        assert!(!f.opens("0xabc", Some("evil.test"), m));
        assert!(!f.opens("0xdef", Some("login.example.org"), m));
        assert!(!f.opens("0xabc", Some("login.example.org"), Duration::ZERO));
    }
}
