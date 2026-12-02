//! A text field that got the focus before it could be offered, tried
//! again while it keeps the focus: a page still laying out its
//! autofocused field gives no size in the focus event (its size is asked
//! again every `TICK`), and the browser extension's content script starts
//! only when the page is idle (its report wakes the try). Up to `FOR`
//! after the focus; the first try that makes a target is handled as that
//! focus (one bubble). Another focus event, or the field's blur, ends it.

use std::sync::Arc;
use std::time::Duration;

use super::atspi::watch::Focus;
use super::target::Again;
use crate::service::Core;

/// How often a field without a size is asked for it.
pub const TICK: Duration = Duration::from_millis(200);
/// How long after the focus it is tried again.
pub const FOR: Duration = Duration::from_secs(3);

impl Core {
    /// `f` made no target for a reason that may pass (`again`).
    pub(super) fn autofill_pending(self: &Arc<Self>, f: Focus, moved: bool, again: Again) {
        let seq = {
            let mut s = self.autofill.lock().unwrap();
            s.pending_seq += 1;
            s.pending = Some((s.pending_seq, f.object.clone()));
            s.pending_seq
        };
        let me = self.clone();
        spectra_rt::spawn(async move { me.autofill_retry(seq, f, moved, again).await });
    }

    /// Whether wait `seq` is still the one and its field has the focus.
    fn autofill_waiting(&self, seq: u64, object: &(String, String)) -> bool {
        let s = self.autofill.lock().unwrap();
        s.pending.as_ref().is_some_and(|(n, _)| *n == seq) && s.focus.as_ref() == Some(object)
    }

    async fn autofill_retry(self: Arc<Self>, seq: u64, mut f: Focus, moved: bool, again: Again) {
        let mut reports = self.browsers.changes();
        let until = spectra_rt::time::sleep(FOR);
        let mut until = std::pin::pin!(until);
        let mut sized = again != Again::Size;
        loop {
            spectra_rt::select! {
                () = spectra_rt::time::sleep(TICK), if !sized => {}
                r = reports.changed() => if r.is_err() { break },
                () = &mut until => break,
            }
            if !self.autofill_waiting(seq, &f.object) {
                return;
            }
            if !sized {
                let probe = self.fill_ports.lock().unwrap().field.clone();
                match probe.extents(&f.object).await {
                    Some(e) if e.2 > 0 && e.3 > 0 => {
                        f.extents = e;
                        sized = true;
                    }
                    _ => continue,
                }
            }
            match self.autofill_target(&f).await {
                Ok(t) => {
                    // Checked again: the target took a while.
                    let quiet = {
                        let mut s = self.autofill.lock().unwrap();
                        if !(s.pending.as_ref().is_some_and(|(n, _)| *n == seq)
                            && s.focus.as_ref() == Some(&f.object))
                        {
                            return;
                        }
                        s.pending = None;
                        s.quiet()
                    };
                    self.autofill_focus(t, moved, quiet);
                    return;
                }
                Err(m) if m.again.is_some() => {
                    if m.again == Some(Again::Size) {
                        sized = false;
                    }
                }
                Err(_) => break,
            }
        }
        let mut s = self.autofill.lock().unwrap();
        if s.pending.as_ref().is_some_and(|(n, _)| *n == seq) {
            s.pending = None;
        }
    }
}
