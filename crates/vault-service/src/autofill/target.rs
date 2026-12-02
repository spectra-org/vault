//! Which focus is a bubble's target: a login field of the focused window,
//! its kind and page from AT-SPI or, in a browser with the extension, from
//! the extension's report (115). A field AT-SPI calls a login field that
//! still makes no target says why (`Skip`), for the log.

use std::time::{Duration, Instant};

use spectra_vault_core::browser::FieldKind;

use super::atspi::watch::Focus;
use super::atspi::wire::ROLE_PASSWORD_TEXT;
use super::bubble::{Target, field_rect};
use super::classify::{LoginField, login_field, one_line};
use crate::browser::Sensed;
use crate::service::Core;

/// The extension's focus report and AT-SPI's event race: one this much
/// older counts as the same focus; a newer one is waited for this long.
const SENSED_BEFORE: Duration = Duration::from_millis(250);
const SENSED_WAIT: Duration = Duration::from_millis(300);

/// Why a focus made no target: None when it was no login field at all
/// (nothing to log), else the reason.
pub type Skip = Option<&'static str>;

/// What a text field that made no target yet still waits for (`pending`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Again {
    /// Its size: a page still laying out an autofocused field.
    Size,
    /// The extension's report (its content script starts when the page
    /// is idle), with no page AT-SPI can tell.
    Report,
}

/// A focus that made no target: why (for the log) and whether it may
/// pass while the field keeps the focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Miss {
    pub why: Skip,
    pub again: Option<Again>,
}

impl From<Skip> for Miss {
    fn from(why: Skip) -> Self {
        Self { why, again: None }
    }
}

impl Core {
    /// The extension's field for an AT-SPI target whose report came after
    /// the bubble (a content script that starts when the page is idle, a
    /// window that got the keyboard back): same kind, same page host.
    pub(super) fn late_report(&self, t: &Target) -> Option<crate::browser::Target> {
        if t.browser.is_some() || t.host.is_none() {
            return None;
        }
        let (session, field) = self.browsers.reported(t.window.pid)?;
        let kind = match field.kind {
            FieldKind::Username => LoginField::Username,
            FieldKind::Password | FieldKind::NewPassword => LoginField::Password,
            FieldKind::Code => LoginField::Code,
        };
        let b = crate::browser::Target { session, field };
        (kind == t.field && b.host() == t.host).then_some(b)
    }

    /// The target for a focus, when it is a login field of the focused window.
    pub(super) async fn autofill_target(&self, f: &Focus) -> Result<Target, Miss> {
        // Only a text field can be one the page reports: no wait otherwise
        // (the events are handled one by one).
        let text = f.role == ROLE_PASSWORD_TEXT || one_line(f.role, &f.states);
        let looks = text && (f.role == ROLE_PASSWORD_TEXT || f.password_near);
        let skip = |why: &'static str| Miss::from(looks.then_some(why));
        let pends = |why: &'static str, again| Miss {
            why: looks.then_some(why),
            again: text.then_some(again),
        };
        let window = self.fill_ports.lock().unwrap().window.clone();
        let win = spectra_rt::spawn_blocking(move || window.active())
            .await
            .ok()
            .flatten()
            .ok_or_else(|| skip("no window has the focus"))?;
        if f.pid == 0 || win.pid != f.pid {
            return Err(skip("the field's app is not the focused window"));
        }
        let code_s = Duration::from_secs(u64::from(self.cfg().autofill.code_s));
        let code_step = self
            .autofill
            .lock()
            .unwrap()
            .filled
            .as_ref()
            .is_some_and(|d| d.opens(&win.address, f.host.as_deref(), code_s));
        let rect = field_rect(&win, f.extents)
            .ok_or_else(|| pends("the field has no size (yet)", Again::Size))?;
        let since = Instant::now()
            .checked_sub(SENSED_BEFORE)
            .unwrap_or_else(Instant::now);
        let wait = if text { SENSED_WAIT } else { Duration::ZERO };
        let sensed = self.browsers.sensed(win.pid, since, wait).await;
        let atspi = |field| {
            let page = self.fill_ports.lock().unwrap().page.clone();
            let (host, url) =
                super::page::or_reported(&*page, win.pid, f.host.clone(), f.url.clone());
            (field, host, url, f.code_like, None)
        };
        let (field, host, url, code_like, browser) = match sensed {
            Sensed::None => atspi(
                login_field(f.role, &f.states, f.password_near, code_step)
                    .ok_or(Miss::from(None))?,
            ),
            // The extension is there but reports no login field. Its
            // content script may not run in this page (an older add-on, a
            // page loaded before it, its link back after a vault restart):
            // inside a web page AT-SPI's login field stands; the address
            // bar (no page) gets nothing.
            Sensed::Nothing => match login_field(f.role, &f.states, f.password_near, code_step) {
                Some(field) if f.host.is_some() => {
                    super::log::line(format_args!(
                        "{}: the extension reported no field here; the accessibility tree's {} field counts",
                        win.class,
                        field.word()
                    ));
                    atspi(field)
                }
                _ => {
                    return Err(pends(
                        "the extension reports no login field (yet)",
                        Again::Report,
                    ));
                }
            },
            Sensed::Field(session, r) => {
                let field = match r.kind {
                    FieldKind::Username => LoginField::Username,
                    FieldKind::Password | FieldKind::NewPassword => LoginField::Password,
                    FieldKind::Code if code_step => LoginField::Code,
                    FieldKind::Code => {
                        return Err(Some("a code field outside a code step").into());
                    }
                };
                let t = crate::browser::Target { session, field: r };
                (
                    field,
                    t.host(),
                    Some(t.url()),
                    t.field.kind == FieldKind::Code,
                    Some(t),
                )
            }
        };
        // A frame of another origin (an ad's form) is never sure; a user
        // name field only by the page's word (AT-SPI's "password near"
        // also counts a hidden sign-in dialog's field).
        let sure = host.is_some()
            && match &browser {
                Some(_) => f.host.is_none() || f.host == host,
                None => f.role == ROLE_PASSWORD_TEXT,
            };
        Ok(Target {
            field,
            window: win,
            host,
            url,
            rect,
            object: f.object.clone(),
            code_like,
            sure,
            browser,
            at: Instant::now(),
        })
    }
}
