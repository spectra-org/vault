//! A bubble lives only on its field: the field (its AT-SPI object) must still exist.
//! Asked only while a bubble shows and only on events: a compositor
//! event (a workspace switch, a window opened or closed), the window
//! coming back, and once `WATCHDOG` after the bubble opened. No timer asks
//! the accessibility bus over and over. A field that is gone (or can't be
//! asked) ends the bubble for good: it is forgotten, so nothing brings
//! it back.

use std::sync::Arc;
use std::time::Duration;

use super::bubble::Target;
use crate::service::Core;

/// One look at the field this long after a bubble opened (a page that
/// went away without a focus event, e.g. after an auto-fill).
pub const WATCHDOG: Duration = Duration::from_secs(4);

impl Core {
    /// Whether the field of `t` still exists (None: can't tell).
    pub(super) async fn autofill_alive(&self, object: &(String, String)) -> bool {
        let probe = self.fill_ports.lock().unwrap().field.clone();
        probe.alive(object).await == Some(true)
    }

    /// Arms the one-shot look for bubble `id`.
    pub(super) fn autofill_watchdog(self: &Arc<Self>, id: u64, t: &Target) {
        let me = self.clone();
        let object = t.object.clone();
        spectra_rt::spawn(async move {
            spectra_rt::time::sleep(WATCHDOG).await;
            if me.autofill_current(id) && !me.autofill_alive(&object).await {
                me.autofill_forget(&object);
            }
        });
    }

    /// A compositor event: the field of the bubble showing still there?
    pub async fn autofill_anchor(self: &Arc<Self>) {
        let object = {
            let s = self.autofill.lock().unwrap();
            s.shown.as_ref().map(|(_, t)| t.object.clone())
        };
        if let Some(o) = object
            && !self.autofill_alive(&o).await
        {
            self.autofill_forget(&o);
        }
    }

    /// The field `object` is gone: its bubble closes and nothing about it
    /// is kept (no return with its window, no fill key target).
    pub(super) fn autofill_forget(&self, object: &(String, String)) {
        let mine = {
            let mut s = self.autofill.lock().unwrap();
            if s.last.as_ref().is_some_and(|t| t.object == *object) {
                s.last = None;
            }
            if s.focus.as_ref() == Some(object) {
                s.focus = None;
            }
            s.away = false;
            s.shown.as_ref().is_some_and(|(_, t)| t.object == *object)
        };
        if mine {
            self.autofill_hide();
        }
    }
}
