//! What the autofill bubble shows for a target (AF1): the open accounts'
//! matches as soon as one account is open, a quiet "Unlock <name>…" row
//! per locked account (never waiting for all of them), the inline unlock
//! of one account when asked (or when it is the only one and locked; with
//! the finger while a key is held, 171), "Other logins…" expanded in place
//! (every match and a search over every login), the code step.

use spectra_vault_core::model::Status;
use spectra_vault_core::sheet::{CrossFill, LockedAccount, Sheet};

use super::bubble::Target;
use super::classify::LoginField;
use super::matching;
use super::rules::Page;
use crate::service::Core;

/// What the bubble is showing besides the logins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Logins,
    /// "Other logins…": everything, with the search.
    Expanded,
    /// The inline unlock of this account.
    Unlock(String),
    /// "Fill this login here?" for a pick not for the page (its item id).
    Confirm(String),
}

impl Core {
    /// Whether an account allowed in `class` (114) is open.
    pub(crate) fn autofill_open_here(&self, class: &str) -> bool {
        let v = self.vault.lock().unwrap();
        v.names()
            .iter()
            .any(|n| v.is_open(n) && v.scopes().allows(n, class))
    }

    /// The accounts as `class` sees them, for the log: `open here: none;
    /// locked here: personal; kept out: work`.
    pub(crate) fn autofill_accounts_here(&self, class: &str) -> String {
        let locked: Vec<String> = self
            .autofill_locked(class)
            .into_iter()
            .map(|a| a.name)
            .collect();
        let v = self.vault.lock().unwrap();
        let (mut open, mut out) = (Vec::new(), Vec::new());
        for n in v.names() {
            if !v.scopes().allows(&n, class) {
                out.push(n);
            } else if v.is_open(&n) {
                open.push(n);
            }
        }
        let list = |l: &[String]| {
            if l.is_empty() {
                "none".to_string()
            } else {
                l.join(", ")
            }
        };
        let mut s = format!("open here: {}; locked here: {}", list(&open), list(&locked));
        if !out.is_empty() {
            s.push_str(&format!("; kept out of {class}: {}", out.join(", ")));
        }
        s
    }

    /// Accounts that are locked and could be unlocked here (and are
    /// allowed in `class`, 114).
    pub(crate) fn autofill_locked(&self, class: &str) -> Vec<LockedAccount> {
        let locked: Vec<LockedAccount> = self
            .state
            .borrow()
            .accounts
            .iter()
            .filter(|a| a.status == Status::Locked && a.login == "ok")
            .map(|a| LockedAccount {
                name: a.name.clone(),
                pin: a.pin,
            })
            .collect();
        // The state is let go first: `publish` holds the vault, then the state.
        let v = self.vault.lock().unwrap();
        locked
            .into_iter()
            .filter(|a| v.scopes().allows(&a.name, class))
            .collect()
    }

    /// The suggestion this bubble carries ("Only <account> here?"): kept
    /// for the bubble showing, None for any other.
    fn autofill_suggest(&self, t: &Target) -> Option<String> {
        let s = self.autofill.lock().unwrap();
        match &s.suggest {
            Some((object, account)) if *object == t.object => Some(account.clone()),
            _ => None,
        }
    }

    /// The sheet for a target now; None: nothing to offer.
    pub(super) fn autofill_sheet(
        &self,
        t: &Target,
        keyboard: bool,
        view: &View,
        error: String,
    ) -> Option<Sheet> {
        let private = self.private();
        let cfg = self.cfg();
        let locked_now = self.autofill_locked(&t.window.class);
        // The finger each locked account would offer (asked before the
        // vault is held: `finger_offer` takes the held keys).
        let offers: Vec<_> = locked_now
            .iter()
            .map(|a| (a.name.clone(), self.finger_offer(&a.name)))
            .collect();
        let suggest = self.autofill_suggest(t);
        let bound = self.autofill.lock().unwrap().bound_key.clone();
        let v = self.vault.lock().unwrap();
        let mut s = Sheet::Autofill {
            app: t.window.class.clone(),
            host: if private {
                String::new()
            } else {
                t.host.clone().unwrap_or_default()
            },
            x: t.rect.0,
            y: t.rect.1,
            w: t.rect.2,
            h: t.rect.3,
            field: t.field.word().into(),
            choices: Vec::new(),
            code: None,
            code_item: String::new(),
            code_id: String::new(),
            locked: String::new(),
            pin: false,
            passkey: String::new(),
            keyboard,
            error,
            more: 0,
            hint: super::binds::hint(cfg.autofill.hint_key.as_deref(), bound.as_deref()),
            unlock: Vec::new(),
            expanded: false,
            all: Vec::new(),
            suggest: String::new(),
            confirm: None,
            finger: None,
        };
        let Sheet::Autofill {
            choices,
            code,
            code_item,
            code_id,
            locked,
            pin,
            passkey,
            more,
            unlock,
            expanded,
            all,
            suggest: suggested,
            confirm,
            finger,
            ..
        } = &mut s
        else {
            return None;
        };
        if let View::Confirm(id) = view {
            let (_, item) = v.item(id)?;
            let shown = |h: String| if private { String::new() } else { h };
            *confirm = Some(Box::new(CrossFill {
                id: id.clone(),
                name: item.name.clone(),
                from: shown(item.host()),
                to: shown(t.host.clone().unwrap_or_default()),
                remember: !private && super::cross::page_origin(t).is_some(),
            }));
            return Some(s);
        }
        if t.field == LoginField::Code {
            let filled = self.autofill.lock().unwrap().filled.clone();
            let id = filled?.item;
            *code = Some(Box::new(v.code(&id)?));
            *code_item = v.item(&id).map(|(_, i)| i.name.clone()).unwrap_or_default();
            *code_id = id;
            return Some(s);
        }
        // Open accounts allowed here (114).
        let any_open = v
            .names()
            .iter()
            .any(|n| v.is_open(n) && v.scopes().allows(n, &t.window.class));
        // The inline unlock: asked for, or the only account and locked.
        let asked = match view {
            View::Unlock(n) => locked_now.iter().find(|a| a.name == *n),
            _ if !any_open && locked_now.len() == 1 => locked_now.first(),
            _ => None,
        };
        if let Some(a) = asked {
            *locked = a.name.clone();
            *pin = a.pin;
            *finger = offers
                .into_iter()
                .find(|(n, _)| *n == a.name)
                .and_then(|(_, f)| f)
                .map(Box::new);
            return Some(s);
        }
        *unlock = locked_now;
        let target = matching::Target {
            class: &t.window.class,
            page: t.host.as_deref().map(|host| Page {
                host,
                url: t.url.as_deref(),
            }),
            default: cfg.autofill.default_match,
        };
        if *view == View::Expanded && any_open {
            *expanded = true;
            (*choices, *all) = v.autofill_expanded(target, private);
        } else {
            (*choices, *more) = v.autofill_matches(target, private);
            if !choices.is_empty() {
                *suggested = suggest.unwrap_or_default();
            }
        }
        if let Some(h) = &t.host {
            *passkey = v
                .passkeys_for(h, &[])
                .first()
                .map(|c| c.passkey.user_name.clone())
                .unwrap_or_default();
        }
        // No page to match in a browser that never tells one (qutebrowser
        // without its bridge): "Other logins…" alone still offers the search.
        let pageless = t.host.is_none() && *more > 0 && super::page::tells_no_page(&t.window.class);
        // `others`: a login field without a login of its own gets
        // "Other logins…" alone too (a login saved for another host of the
        // same sign-in, picked after the question).
        let others = cfg.autofill.others && t.sure && any_open && choices.is_empty() && !*expanded;
        if others && *more == 0 {
            *more = v.autofill_expanded(target, private).1.len();
        }
        let others = others && *more > 0;
        (!choices.is_empty() || !unlock.is_empty() || *expanded || pageless || others).then_some(s)
    }
}

/// The bubble asks for an unlock (it keeps the keyboard it may take).
pub fn asks_unlock(s: &Sheet) -> bool {
    matches!(s, Sheet::Autofill { locked, .. } if !locked.is_empty())
}
