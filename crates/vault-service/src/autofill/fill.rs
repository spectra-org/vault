//! The Fill operation (`fill` from the shell's `spectra:vault_fill`, or
//! `spectra-vault fill`): the focused window (Hyprland), its focused field
//! and page host (AT-SPI, where the app tells), the matching logins in the
//! WL1 sheet, then the answer: type into that window (only if it still has
//! the focus after `[vault.type] delay_ms`) or copy. No login field and
//! no login for the window: `[autofill] fallback` (nothing by default,
//! a short hint, the picker, or the Passwords app with its search).

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use anyhow::{anyhow, bail};
use spectra_vault_core::config::Fallback;
use spectra_vault_core::model::Field;
use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::Sheet;

use super::atspi::AtSpi;
use super::field::{FieldKind, FieldProbe, Focused, NoFields};
use super::window::{HyprWindow, WindowProbe};
use crate::output::mods::{Evdev, ModifierProbe};
use crate::output::typer::{FocusProbe, Typer};
use crate::service::core::Core;
use crate::service::sheets::WAIT;

/// The fill key's hint where there is nothing to fill, and how long it stays.
pub const HINT_TEXT: &str = "No login field here";
pub const HINT: Duration = Duration::from_millis(1600);

/// The adapters a fill uses (fakes in tests).
pub struct Ports {
    pub window: Arc<dyn WindowProbe>,
    pub field: Arc<dyn FieldProbe>,
    /// Held modifiers: nothing is typed while one is down.
    pub mods: Arc<dyn ModifierProbe>,
    /// The page origin where the accessibility tree has none (qutebrowser).
    pub page: Arc<dyn super::page::PageProbe>,
}

impl Ports {
    /// Hyprland and the accessibility bus. Nothing runs until a fill.
    pub fn real() -> Self {
        Self {
            window: Arc::new(HyprWindow),
            field: Arc::new(AtSpi::default()),
            mods: Arc::new(Evdev),
            page: Arc::new(super::page::QuteBridge::default()),
        }
    }
}

/// What the WL1 answer asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Type,
    Copy(Field),
}

/// `<row id>|type`, `|password`, `|username`, `|totp`.
pub fn parse_choice(c: &str) -> Option<(&str, Action)> {
    let (id, what) = c.rsplit_once('|')?;
    let a = match what {
        "type" => Action::Type,
        "password" => Action::Copy(Field::Password),
        "username" => Action::Copy(Field::Username),
        "totp" => Action::Copy(Field::Totp),
        _ => return None,
    };
    (!id.is_empty()).then_some((id, a))
}

/// What "type" types: the password alone into a password field (or for an
/// item without a user name), else user name, Tab, password.
pub fn type_field(focused: &Focused, has_username: bool) -> Field {
    if focused.password() || !has_username {
        Field::Password
    } else {
        Field::Login
    }
}

pub(crate) fn app_name(class: &str) -> String {
    let s = class.rsplit('.').next().unwrap_or(class);
    // Spectra's apps: `spectra-calendar` is "Calendar".
    let s = s
        .strip_prefix("spectra-")
        .filter(|r| !r.is_empty())
        .unwrap_or(s);
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_else(|| "the app".into())
}

impl Core {
    /// What every typing uses: the keyboard, the focus, the held modifiers.
    pub(crate) fn typing_ports(
        &self,
    ) -> (Arc<dyn Typer>, Arc<dyn FocusProbe>, Arc<dyn ModifierProbe>) {
        let mods = self.fill_ports.lock().unwrap().mods.clone();
        (self.deps.typer.clone(), self.deps.focus.clone(), mods)
    }

    /// Fill (WL1): see the module doc. The note is for a toast.
    pub async fn fill(self: &Arc<Self>) -> anyhow::Result<String> {
        let cfg = self.cfg();
        // AF1: a login field has the focus: the bubble with the keyboard.
        if cfg.autofill.enable && self.autofill_key().await {
            return Ok(String::new());
        }
        if !cfg.fill.enable {
            bail!("fill is off ([vault.fill] enable)");
        }
        let (window, field) = {
            let p = self.fill_ports.lock().unwrap();
            (p.window.clone(), p.field.clone())
        };
        let win = spectra_rt::spawn_blocking(move || window.active())
            .await
            .ok()
            .flatten()
            .ok_or_else(|| anyhow!("no focused window"))?;
        let probe: Arc<dyn FieldProbe> = if cfg.fill.atspi && win.pid > 0 {
            field
        } else {
            Arc::new(NoFields)
        };
        let mut focused = probe.focused(win.pid).await;
        let field_here = matches!(focused.kind, FieldKind::Password | FieldKind::Text);
        if field_here {
            let page = self.fill_ports.lock().unwrap().page.clone();
            (focused.host, focused.url) =
                super::page::or_reported(&*page, win.pid, focused.host, focused.url);
        }
        self.fill_window(win, focused, field_here, None).await
    }

    /// What a fill does once the window and its field are known: unlock
    /// when needed, ask with WL1, then type or copy. `request`: asked by
    /// the app itself (`fill_request`), its name for the sheet; it types
    /// without `[type] enable` and never falls back.
    pub(crate) async fn fill_window(
        self: &Arc<Self>,
        win: super::window::Window,
        focused: Focused,
        field_here: bool,
        request: Option<&str>,
    ) -> anyhow::Result<String> {
        let cfg = self.cfg();
        let fallback = cfg.autofill.fallback;
        let name = request.map_or_else(|| app_name(&win.class), str::to_string);
        // Only the accounts this app may see (114).
        let open = self.autofill_open_here(&win.class);
        // Locked and no field: no unlock just to find nothing to fill.
        if !open && !field_here && fallback != Fallback::Picker {
            super::log::line(format_args!(
                "fill: {}: no login field and nothing open here, fallback {fallback:?}",
                win.class
            ));
            return self.fill_fallback(fallback).await;
        }
        if !open {
            let account = self
                .autofill_locked(&win.class)
                .into_iter()
                .next()
                .map(|a| a.name)
                .ok_or_else(|| anyhow!("no account to unlock for {}", win.class))?;
            super::log::line(format_args!("fill: {}: the unlock of {account}", win.class));
            let why = format!("Fill into {name}");
            self.unlock_with_sheet(Some(&account), &why).await?;
        }
        let private = self.private();
        let target = super::matching::Target {
            class: &win.class,
            page: focused.host.as_deref().map(|host| super::rules::Page {
                host,
                url: focused.url.as_deref(),
            }),
            default: cfg.autofill.default_match,
        };
        let choices = self.vault.lock().unwrap().fill_candidates(target, private);
        let matched = choices.iter().any(|r| r.matched);
        if !matched && !field_here && fallback != Fallback::Picker && request.is_none() {
            return self.fill_fallback(fallback).await;
        }
        if choices.is_empty() {
            bail!("no login to fill");
        }
        let host = if private {
            String::new()
        } else {
            focused.host.clone().unwrap_or_default()
        };
        let sheet = Sheet::WhichLogin {
            app: request.map_or_else(|| win.class.clone(), str::to_string),
            // Pre-searched by the server only when a login matches it.
            query: if request.is_some() && matched {
                host.clone()
            } else {
                String::new()
            },
            host,
            password_field: focused.password(),
            choices: choices.clone(),
            request: request.is_some(),
        };
        let a = self
            .ask_once(sheet, WAIT)
            .await
            .ok_or_else(|| anyhow!("no answer (is the sheets app there?)"))?;
        if !a.ok {
            bail!("cancelled");
        }
        let (id, action) =
            parse_choice(&a.choice).ok_or_else(|| anyhow!("an answer it can't read"))?;
        let Some(row) = choices.iter().find(|r| r.id == id) else {
            bail!("not one of the logins offered");
        };
        match action {
            Action::Type if request.is_some() => {
                let f = type_field(&focused, row.has_username);
                self.type_into(id, f, win.address.clone(), false).await?;
                Ok(format!("Filled into {name}"))
            }
            Action::Type if cfg.typing.enable => {
                let f = type_field(&focused, row.has_username);
                self.type_(id, f, win.address.clone()).await?;
                self.fill_recorded(&win.class, id);
                // The code step as after the bubble's fill.
                if cfg.autofill.enable {
                    self.autofill_after_fill(&win, focused.host.clone(), id, row.has_totp)
                        .await;
                }
                Ok(format!("Filled into {name}"))
            }
            Action::Type => self.copy(id, Field::Password).await,
            Action::Copy(f) => self.copy(id, f).await,
        }
    }

    /// No login field and no login for the window: `[autofill] fallback`.
    async fn fill_fallback(self: &Arc<Self>, fallback: Fallback) -> anyhow::Result<String> {
        if fallback == Fallback::None {
            return Ok(String::new());
        }
        if fallback == Fallback::Passwords {
            spectra_rt::spawn_blocking(crate::cli::app_open).await??;
            // To a running app now; else kept for the next one.
            if self.app.send(ServerMsg::SearchOpen).is_err() {
                self.search_open.store(true, Ordering::Relaxed);
            }
            return Ok(String::new());
        }
        let me = self.clone();
        spectra_rt::spawn(async move {
            let text = HINT_TEXT.to_string();
            me.ask_once(Sheet::Hint { text }, HINT).await;
        });
        Ok(HINT_TEXT.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::autofill::field::FieldKind;

    #[test]
    fn choices() {
        assert_eq!(parse_choice("p:1|type"), Some(("p:1", Action::Type)));
        assert_eq!(
            parse_choice("p:a|b|password"),
            Some(("p:a|b", Action::Copy(Field::Password)))
        );
        assert_eq!(
            parse_choice("p:1|totp"),
            Some(("p:1", Action::Copy(Field::Totp)))
        );
        assert_eq!(parse_choice("p:1|notes"), None);
        assert_eq!(parse_choice("|type"), None);
        assert_eq!(parse_choice("p:1"), None);
    }

    #[test]
    fn what_type_types() {
        let pw = Focused {
            kind: FieldKind::Password,
            ..Default::default()
        };
        assert_eq!(type_field(&pw, true), Field::Password);
        assert_eq!(type_field(&Focused::default(), true), Field::Login);
        assert_eq!(type_field(&Focused::default(), false), Field::Password);
        assert_eq!(app_name("org.gnome.Forge"), "Forge");
        assert_eq!(app_name("firefox"), "Firefox");
        assert_eq!(app_name("spectra-calendar"), "Calendar");
        assert_eq!(app_name("spectra"), "Spectra");
        assert_eq!(app_name(""), "the app");
    }
}
