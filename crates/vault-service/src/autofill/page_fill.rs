//! Filling through a page bridge (qutebrowser's hook, `page::QuteBridge`):
//! like the browser extension's fill (115), the values go into the page's
//! fields by its DOM, nothing is typed. Only for a page the bridge itself
//! reported, only a login meant for it, only into the focused window.

use std::sync::Arc;

use anyhow::{anyhow, bail};
use spectra_vault_core::model::Field;

use super::bubble::Target;
use super::cross::for_page;
use super::page::{PageFill, tells_no_page};
use super::rules::Page;
use crate::service::Core;

impl Core {
    /// Fills `field` of item `id` into `t` through its app's bridge. None:
    /// no bridge for it (the caller types).
    pub(super) async fn page_fill(
        self: &Arc<Self>,
        t: &Target,
        id: &str,
        field: Field,
        submit: bool,
        cross: bool,
    ) -> Option<anyhow::Result<()>> {
        if !tells_no_page(&t.window.class) {
            return None;
        }
        let probe = self.fill_ports.lock().unwrap().page.clone();
        // The page the bubble was for: in these apps it came from the bridge
        // (`page::or_reported`). The app checks it is still the focused one
        // (a bubble with the keyboard has it unfocused just now).
        let origin = super::page::bare_origin(t.url.as_deref()?.strip_suffix('/')?)?;
        if probe.origin(t.window.pid).is_some_and(|now| now != origin) {
            return Some(Err(anyhow!("the page changed: nothing filled")));
        }
        let fill = match self.page_fill_values(&origin, id, field, submit, cross) {
            Ok(f) => f,
            Err(e) => return Some(Err(e)),
        };
        if self.deps.focus.focused().as_deref() != Some(t.window.address.as_str()) {
            return Some(Err(anyhow!("the window changed: nothing filled")));
        }
        self.touch();
        let _quiet = self.autofill_typing();
        let pid = t.window.pid;
        match spectra_rt::spawn_blocking(move || probe.fill(pid, &fill)).await {
            Ok(r) => r,
            Err(_) => Some(Err(anyhow!("the fill stopped"))),
        }
    }

    fn page_fill_values(
        &self,
        origin: &str,
        id: &str,
        field: Field,
        submit: bool,
        cross: bool,
    ) -> anyhow::Result<PageFill> {
        let host = spectra_vault_core::browser::origin_host(origin)
            .ok_or_else(|| anyhow!("a page without a host"))?;
        let url = format!("{origin}/");
        let default = self.cfg().autofill.default_match;
        let v = self.vault.lock().unwrap();
        let (_, item) = v
            .item(id)
            .ok_or_else(|| anyhow!("no such item (locked?)"))?;
        let page = Page {
            host: &host,
            url: Some(&url),
        };
        if !cross && !for_page(item, page, default) {
            bail!("that login is not for {host}: nothing filled");
        }
        let get = |f: Field| v.secret(id, f).map(|s| s.expose().to_string());
        let (username, password, code) = match field {
            Field::Login => (
                Some(get(Field::Username)?),
                Some(get(Field::Password)?),
                None,
            ),
            Field::Password => (None, Some(get(Field::Password)?), None),
            Field::Username => (Some(get(Field::Username)?), None, None),
            Field::Totp => (None, None, Some(get(Field::Totp)?)),
            _ => bail!("only logins fill into a page"),
        };
        Ok(PageFill {
            origin: origin.to_string(),
            username,
            password,
            code,
            submit,
        })
    }
}
