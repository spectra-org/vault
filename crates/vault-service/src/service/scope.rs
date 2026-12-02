//! The app rules on the service (114): the Passwords app's switches, the
//! fill counts and the one-time suggestion (on the account page, or in
//! the bubble with `[autofill] suggest = "bubble"`).

use anyhow::bail;

use spectra_vault_core::config::Suggest;
use spectra_vault_core::protocol::ClientMsg;

use super::core::Core;
use crate::vault::split_id;

impl Core {
    /// Every listed account's name (locked ones too).
    pub(crate) fn account_names(&self) -> Vec<String> {
        self.state
            .borrow()
            .accounts
            .iter()
            .map(|a| a.name.clone())
            .collect()
    }

    /// `scope`, `scope_forget`, `scope_suggest` from the Passwords app or the CLI.
    pub fn scope_msg(&self, m: ClientMsg) -> anyhow::Result<()> {
        match m {
            ClientMsg::Scope { account, app, on } => self.set_scope(&account, &app, on),
            ClientMsg::ScopeForget { app } => self.forget_scope(&app),
            ClientMsg::ScopeSuggest { account, app, yes } => {
                if !self.account_names().contains(&account) {
                    bail!("no account {account}");
                }
                self.scope_answered(&app, &account, yes);
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// An account on or off in one app (`app` ""; the other apps).
    pub fn set_scope(&self, account: &str, app: &str, on: bool) -> anyhow::Result<()> {
        if !self.account_names().iter().any(|n| n == account) {
            bail!("no account {account}");
        }
        let r = self.vault.lock().unwrap().change_scopes(|s| {
            if app.trim().is_empty() {
                s.set_others(account, on);
            } else {
                s.set_app(account, app, on);
            }
        });
        self.publish();
        r
    }

    /// Forgets an app's rules and counts.
    pub fn forget_scope(&self, app: &str) -> anyhow::Result<()> {
        let r = self.vault.lock().unwrap().change_scopes(|s| s.forget(app));
        self.publish();
        r
    }

    /// A fill of item `id` went into `class`: counted for the suggestion.
    pub(crate) fn fill_recorded(&self, class: &str, id: &str) {
        let Some((account, _)) = split_id(id) else {
            return;
        };
        let r = self
            .vault
            .lock()
            .unwrap()
            .change_scopes(|s| s.record(class, account));
        if let Err(e) = r {
            eprintln!("vault: scopes.json: {e:#}");
        }
        self.publish();
    }

    /// The account the next bubble in `class` may suggest alone there.
    pub(crate) fn scope_suggestion(&self, class: &str) -> Option<String> {
        let cfg = self.cfg().autofill;
        if cfg.suggest != Suggest::Bubble {
            return None;
        }
        let after = cfg.suggest_after;
        let names = self.account_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.vault
            .lock()
            .unwrap()
            .scopes()
            .suggestion(class, &names, after)
    }

    /// The suggestion was shown in `class` (answered `yes`: `account` only).
    pub(crate) fn scope_answered(&self, class: &str, account: &str, yes: bool) {
        let names = self.account_names();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let r = self.vault.lock().unwrap().change_scopes(|s| {
            if yes {
                s.use_only(class, account, &names);
            } else {
                s.mark_asked(class);
            }
        });
        if let Err(e) = r {
            eprintln!("vault: scopes.json: {e:#}");
        }
        self.publish();
    }
}
