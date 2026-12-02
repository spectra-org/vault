//! "Save login?" / "Update password?" (SV1, 115) after a sign-in the
//! extension caught. A page can make us offer anything, so nothing is
//! written without the user's click on the sheet; the password goes into a
//! `Secret` at once and never reaches the sheet. Not while the screen is
//! shared (`[modes] sharing = "hidden"`), not for a site marked "Never",
//! not when the vault already has it.

use std::sync::Arc;
use std::time::Duration;

use spectra_vault_core::browser::{Submitted, origin_host, web_origin};
use spectra_vault_core::library::{ItemEdit, Link};
use spectra_vault_core::model::ItemKind;
use spectra_vault_core::sheet::Sheet;

use crate::autofill::matching::Target;
use crate::autofill::rules::Page;
use crate::secret::Secret;
use crate::service::Core;
use crate::vault::saved::Saved;

/// How long the sheet stays by itself.
pub const SHOWN_S: u32 = 30;

/// The login's name for a host (`www.` dropped).
fn name_for(host: &str) -> String {
    host.strip_prefix("www.").unwrap_or(host).to_string()
}

impl Core {
    fn saved_as(&self, s: &Submitted, host: &str, password: &Secret) -> Saved {
        let url = format!("{}{}", s.origin, s.path);
        let target = Target {
            class: "",
            page: Some(Page {
                host,
                url: Some(&url),
            }),
            default: self.cfg().autofill.default_match,
        };
        self.vault
            .lock()
            .unwrap()
            .saved_as(target, &s.username, password)
    }

    /// A caught sign-in from browser session `session`.
    pub(crate) async fn browser_submit(self: &Arc<Self>, session: u64, mut s: Submitted) {
        let password = Secret::text(std::mem::take(&mut s.password));
        let cfg = self.cfg();
        if !cfg.enable || !cfg.browser.save || self.private() || password.is_empty() {
            return;
        }
        let Some(host) = origin_host(&s.origin).filter(|_| web_origin(&s.origin)) else {
            return;
        };
        if self.browsers.never.has(&host) || !self.browsers.fresh(&host, &s.username, &password) {
            return;
        }
        let saved = self.saved_as(&s, &host, &password);
        if saved == Saved::Same {
            return;
        }
        let (accounts, locked) = {
            let v = self.vault.lock().unwrap();
            let names = v.names();
            let (mut open, shut): (Vec<String>, Vec<String>) =
                names.into_iter().partition(|n| v.is_open(n));
            open.extend(shut.iter().cloned());
            (open, shut)
        };
        if accounts.is_empty() {
            return;
        }
        let (x, y, w, h) = self.browser_window(session).await;
        let (update, item) = match &saved {
            Saved::Changed { id, name } => (id.clone(), name.clone()),
            _ => (String::new(), String::new()),
        };
        let sheet = Sheet::SaveLogin {
            host: host.clone(),
            username: s.username.clone(),
            update,
            item,
            accounts,
            locked,
            x,
            y,
            w,
            h,
            timeout_s: SHOWN_S,
            error: String::new(),
        };
        let wait = Duration::from_secs(u64::from(SHOWN_S) + 5);
        let Some(a) = self.ask_once(sheet, wait).await else {
            return;
        };
        if !a.ok {
            return;
        }
        let r = match a.choice.as_str() {
            "never" => {
                self.browsers.never.add(&host);
                return;
            }
            "update" => self.save_caught(&s, &host, password, None).await,
            c => match c.strip_prefix("save:") {
                Some(acc) => self.save_caught(&s, &host, password, Some(acc)).await,
                None => return,
            },
        };
        match r {
            Ok(id) => eprintln!("vault: browser: saved a login ({id})"),
            Err(e) => eprintln!("vault: browser: not saved: {e:#}"),
        }
    }

    /// Writes the caught login: into `account` as new (after its unlock),
    /// or over the login it changed. Looked at again after an unlock: what
    /// was locked may hold it already.
    async fn save_caught(
        &self,
        s: &Submitted,
        host: &str,
        password: Secret,
        account: Option<&str>,
    ) -> anyhow::Result<String> {
        if let Some(acc) = account
            && !self.vault.lock().unwrap().is_open(acc)
        {
            self.unlock_with_sheet(Some(acc), &format!("Save the login for {host}"))
                .await?;
        }
        let edit = match self.saved_as(s, host, &password) {
            Saved::Same => return Ok("already saved".into()),
            Saved::Changed { id, .. } => ItemEdit {
                id: Some(id),
                password: Some(password.expose().to_string()),
                ..Default::default()
            },
            Saved::New => ItemEdit {
                account: account
                    .ok_or_else(|| anyhow::anyhow!("which account?"))?
                    .to_string(),
                kind: ItemKind::Login,
                name: Some(name_for(host)),
                username: Some(s.username.trim().to_string()),
                password: Some(password.expose().to_string()),
                links: Some(vec![Link {
                    uri: s.origin.clone(),
                    rule: None,
                }]),
                ..Default::default()
            },
        };
        self.save_item(edit).await
    }

    /// The browser's window on the screen, when it has the focus.
    async fn browser_window(&self, session: u64) -> (i32, i32, i32, i32) {
        let Some(pid) = self.browsers.pid(session) else {
            return (0, 0, 0, 0);
        };
        let window = self.fill_ports.lock().unwrap().window.clone();
        match spectra_rt::spawn_blocking(move || window.active())
            .await
            .ok()
            .flatten()
        {
            Some(w) if w.pid == pid => (w.at.0, w.at.1, w.size.0, w.size.1),
            _ => (0, 0, 0, 0),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::name_for("www.github.com"), "github.com");
        assert_eq!(super::name_for("auth.example.com"), "auth.example.com");
    }
}
