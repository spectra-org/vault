//! The Spectra browser extension's side of the vault (115): client
//! "browser", one session per running browser (`spectra-browser-host`,
//! started by the browser, relays the extension's vault messages here).
//! One UI, two sensors: AT-SPI still says when and where a field has the
//! focus (the bubble's place); while the focused window's browser has a
//! session, the field's kind and frame origin come from the extension and
//! the fill goes into the page by DOM (`fill`) instead of wtype. Caught
//! sign-ins become the "Save login?" sheet (`save`). A browser client may
//! send nothing but these messages (no list, search, reveal).

pub mod fill;
pub mod never;
pub mod peer;
pub mod save;
pub mod session;

use std::sync::Arc;

use spectra_vault_core::browser::FieldReport;
use spectra_vault_core::protocol::ClientMsg;

pub use session::{Browsers, Sensed};

use crate::service::Core;

/// The browser field a bubble is for.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub session: u64,
    pub field: FieldReport,
}

/// The add-on id of the signed 0.1.x builds (before 0.2.1).
const OLD_ADDON: &str = "browser@spectra.local";

/// The log line for a new session: the browser's pid and its add-on; an
/// old one is named, as its page reports lack later fixes.
pub fn opened(pid: u32, addon: &str) -> String {
    let addon = if addon.is_empty() { "unknown" } else { addon };
    let old = if addon == OLD_ADDON {
        ": an old 0.1.x add-on; sign the current one (tools/browser-ext/sign.sh) and install it"
    } else {
        ""
    };
    format!("vault: browser: the extension of pid {pid} connected (add-on {addon}){old}")
}

impl Core {
    /// One message of browser session `id`.
    pub async fn browser_msg(self: &Arc<Self>, id: u64, m: ClientMsg) {
        if self.browsers.note(id, &m) {
            return;
        }
        match m {
            ClientMsg::BrowserSubmit { login } => self.browser_submit(id, login).await,
            ClientMsg::Hello { .. } => {}
            other => eprintln!(
                "vault: browser: refused a {} message (a browser may only report fields and sign-ins)",
                crate::service::account_page::msg_type(&other)
            ),
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
