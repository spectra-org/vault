//! Filling through the extension instead of typing: the value goes into
//! the page's field by DOM (no wtype, no modifier races). The service
//! checks first that the browser's window still has the focus, that the
//! field is still the one focused in it and that the login is for the
//! field's frame origin; the extension checks again on its side (active
//! tab of the focused window, same frame origin, same focused element).

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail};
use spectra_vault_core::browser::{Fill, origin_host};
use spectra_vault_core::model::Field;
use spectra_vault_core::protocol::ServerMsg;

use super::Target;
use crate::autofill::cross::for_page;
use crate::autofill::rules::Page;
use crate::service::Core;

/// How long the extension may take to answer a fill.
const ANSWER: Duration = Duration::from_secs(3);
/// How long a fill waits for its field to have the focus again.
const REFOCUS: Duration = Duration::from_millis(1500);

impl Target {
    /// The page the URI rules compare: host and address (no query).
    pub fn host(&self) -> Option<String> {
        origin_host(&self.field.origin)
    }

    pub fn url(&self) -> String {
        format!("{}{}", self.field.origin, self.field.path)
    }
}

impl Core {
    /// Fills `field` of item `id` into the browser field `t` of `window`
    /// (a Hyprland address); `submit` sends the form after.
    pub(crate) async fn browser_fill(
        self: &Arc<Self>,
        t: &Target,
        window: &str,
        id: &str,
        field: Field,
        submit: bool,
        cross: bool,
    ) -> anyhow::Result<()> {
        if self.deps.focus.focused().as_deref() != Some(window) {
            bail!("the window changed: nothing filled");
        }
        if !self
            .browsers
            .refocused(t.session, &t.field.at, REFOCUS)
            .await
        {
            bail!("another field has the focus: nothing filled");
        }
        let host = t.host().ok_or_else(|| anyhow!("a page without a host"))?;
        let url = t.url();
        let default = self.cfg().autofill.default_match;
        let fill = {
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
            Fill {
                at: t.field.at.clone(),
                origin: t.field.origin.clone(),
                username,
                password,
                code,
                submit,
            }
        };
        self.touch();
        let answer = self
            .browsers
            .ask(t.session, |req| ServerMsg::BrowserFill { req, fill })
            .ok_or_else(|| anyhow!("the browser went away"))?;
        let _quiet = self.autofill_typing();
        match spectra_rt::time::timeout(ANSWER, answer).await {
            Ok(Ok(Ok(()))) => Ok(()),
            Ok(Ok(Err(e))) => Err(anyhow!("the page refused the fill: {e}")),
            _ => Err(anyhow!("the browser did not answer the fill")),
        }
    }
}
