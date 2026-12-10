//! Fill end to end on `Core` with fakes: the focused window and field,
//! a sheets client answering WL1, then typing (with the focus check) or
//! copying. No Hyprland, no accessibility bus, no wtype, no wl-copy.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use spectra_vault_core::config::Config;
use spectra_vault_core::protocol::{Method, ServerMsg};
use spectra_vault_core::sheet::{Answer, Sheet};

use super::Ports;
use super::field::{FieldKind, FixedField, Focused};
use super::window::{FixedWindow, Window};
use crate::accounts::MemStore;
use crate::output::clipboard::FakeClipboard;
use crate::output::typer::{FocusProbe, Typer};
use crate::secret::Secret;
use crate::service::core::{Core, Deps};
use crate::vault::Vault;
use crate::vault::fake::FakeProvider;
use crate::vault::provider::AccountRecord;

pub(crate) const ITEMS: &str = r#"[
 {"id":"1","name":"Example","username":"alice","password":"pw-ex","uris":["https://login.example.org"]},
 {"id":"2","name":"Forge","username":"bob","password":"pw-forge","uris":["app://org.gnome.Forge"]},
 {"id":"3","name":"Other","username":"carol","password":"pw-other","uris":["https://other.net"]}
]"#;

#[derive(Default)]
pub(crate) struct Keys(pub(crate) Mutex<Vec<String>>);
impl Typer for Keys {
    fn text(&self, s: &Secret) -> anyhow::Result<()> {
        self.0.lock().unwrap().push(s.expose().into());
        Ok(())
    }
    fn key(&self, name: &str) -> anyhow::Result<()> {
        self.0.lock().unwrap().push(format!("<{name}>"));
        Ok(())
    }
}
struct At(&'static str);
impl FocusProbe for At {
    fn focused(&self) -> Option<String> {
        Some(self.0.into())
    }
}

pub(crate) struct Rig {
    pub(crate) core: Arc<Core>,
    pub(crate) keys: Arc<Keys>,
    pub(crate) clip: Arc<FakeClipboard>,
}

pub(crate) async fn rig(toml: &str, class: &str, focused: Focused) -> Rig {
    rig_with(toml, class, focused, &[("personal", ITEMS, true)]).await
}

/// `rig` with a real process as the focused window and the real AT-SPI
/// probe and the qutebrowser bridge (the live tests), account "personal"
/// holding `items`.
pub(crate) async fn rig_pid(class: &str, pid: u32, items: &str) -> Rig {
    let r = rig_with("", class, Focused::default(), &[("personal", items, true)]).await;
    {
        let mut p = r.core.fill_ports.lock().unwrap();
        p.window = Arc::new(FixedWindow(Some(Window {
            address: "0xabc".into(),
            class: class.into(),
            pid,
            ..Default::default()
        })));
        p.field = Arc::new(super::atspi::AtSpi::default());
        p.page = Arc::new(super::page::QuteBridge::default());
    }
    r
}

/// An account of a test rig: (name, items, unlocked at the start). Its
/// password is `pw-<name>`.
pub(crate) type FakeAccount<'a> = (&'a str, &'a str, bool);

pub(crate) async fn rig_with(
    toml: &str,
    class: &str,
    focused: Focused,
    accounts: &[FakeAccount<'_>],
) -> Rig {
    rig_reader(
        toml,
        class,
        focused,
        accounts,
        Arc::new(crate::fingerprint::NoReader),
    )
    .await
}

/// `rig_with` and the fingerprint reader `reader`.
pub(crate) async fn rig_reader(
    toml: &str,
    class: &str,
    focused: Focused,
    accounts: &[FakeAccount<'_>],
    reader: Arc<dyn crate::fingerprint::Reader>,
) -> Rig {
    let store = Arc::new(MemStore::default());
    let mut provider = FakeProvider::default();
    for (name, items, _) in accounts {
        let (email, pw) = if *name == "personal" {
            ("a@x".to_string(), "pw-a".to_string())
        } else {
            (format!("{name}@x"), format!("pw-{name}"))
        };
        store.put(AccountRecord {
            name: (*name).into(),
            server: "http://127.0.0.1:1".into(),
            email: email.clone(),
            user_key: format!("pw:{pw}"),
            ..Default::default()
        });
        store
            .caches
            .lock()
            .unwrap()
            .insert((*name).into(), (*items).into());
        provider = provider.with_user(&email, &pw, items);
    }
    let keys = Arc::new(Keys::default());
    let clip = Arc::new(FakeClipboard::default());
    let cfg: Config = spectra_vault_core::config::parse_vault_toml(toml).unwrap();
    let core = Core::new(
        Vault::load(store).unwrap(),
        cfg,
        Deps {
            provider: Arc::new(provider),
            clipboard: clip.clone(),
            typer: keys.clone(),
            focus: Arc::new(At("0xabc")),
            keyring: Arc::new(spectra_secret::FakeStore::default()),
            sheets_app: Arc::new(crate::service::sheets::NoSheetsApp),
            reader,
        },
    );
    *core.fill_ports.lock().unwrap() = Ports {
        window: Arc::new(FixedWindow(Some(Window {
            address: "0xabc".into(),
            class: class.into(),
            pid: 77,
            ..Default::default()
        }))),
        field: Arc::new(FixedField(focused)),
        mods: Arc::new(crate::output::mods::Unknown),
        page: Arc::new(super::page::NoPages),
    };
    for (name, _, open) in accounts {
        if *open {
            let pw = if *name == "personal" {
                "pw-a".to_string()
            } else {
                format!("pw-{name}")
            };
            core.unlock(name, Secret::text(pw), Method::Password)
                .await
                .unwrap();
        }
    }
    Rig { core, keys, clip }
}

/// A sheets client: takes the first sheet, answers `choice` (or cancels
/// with ""), hands the sheet back.
pub(crate) fn answer(core: &Arc<Core>, choice: &'static str) -> spectra_rt::JoinHandle<Sheet> {
    let mut rx = core.sheets.subscribe();
    let core = core.clone();
    spectra_rt::spawn(async move {
        loop {
            if let Ok(ServerMsg::Sheet { id, sheet }) = rx.recv().await {
                core.sheet_answer(
                    id,
                    Answer {
                        ok: !choice.is_empty(),
                        choice: choice.into(),
                        ..Default::default()
                    },
                );
                return sheet;
            }
        }
    })
}

fn web(host: &str, kind: FieldKind) -> Focused {
    Focused {
        kind,
        host: Some(host.into()),
        url: Some(format!("https://{host}/")),
    }
}

#[spectra_rt::test]
async fn browser_password_field_types_the_password_only() {
    let r = rig(
        "[type]\nenable = true\ndelay_ms = 100\n",
        "firefox",
        web("login.example.org", FieldKind::Password),
    )
    .await;
    let sheet = answer(&r.core, "personal:1|type");
    let note = r.core.fill().await.unwrap();
    let Sheet::WhichLogin {
        app,
        host,
        password_field,
        choices,
        ..
    } = sheet.await.unwrap()
    else {
        panic!("WL1")
    };
    assert_eq!(
        (app.as_str(), host.as_str()),
        ("firefox", "login.example.org")
    );
    assert!(password_field);
    assert_eq!(choices.len(), 1);
    assert_eq!(choices[0].id, "personal:1");
    assert!(choices[0].matched);
    assert_eq!(*r.keys.0.lock().unwrap(), ["pw-ex"]);
    assert_eq!(note, "Filled into Firefox");
}

#[spectra_rt::test]
async fn app_without_atspi_types_the_login_or_copies() {
    let r = rig(
        "[type]\nenable = true\ndelay_ms = 100\n",
        "org.gnome.Forge",
        Focused::default(),
    )
    .await;
    let sheet = answer(&r.core, "personal:2|type");
    r.core.fill().await.unwrap();
    let Sheet::WhichLogin { choices, .. } = sheet.await.unwrap() else {
        panic!("WL1")
    };
    assert_eq!(choices[0].name, "Forge");
    assert_eq!(*r.keys.0.lock().unwrap(), ["bob", "<Tab>", "pw-forge"]);

    let _sheet = answer(&r.core, "personal:2|username");
    let note = r.core.fill().await.unwrap();
    assert!(note.starts_with("Username copied"), "{note}");
    assert_eq!(r.clip.text.lock().unwrap().as_deref(), Some("bob"));
}

#[spectra_rt::test]
async fn typing_off_copies_and_cancel_and_off_fail() {
    let r = rig("", "org.gnome.Forge", Focused::default()).await;
    let _sheet = answer(&r.core, "personal:2|type");
    let note = r.core.fill().await.unwrap();
    assert!(note.starts_with("Password copied"), "{note}");
    assert_eq!(r.clip.text.lock().unwrap().as_deref(), Some("pw-forge"));
    assert!(r.keys.0.lock().unwrap().is_empty());

    let _sheet = answer(&r.core, "");
    let e = r.core.fill().await.unwrap_err();
    assert!(format!("{e}").contains("cancelled"));

    // An id that was not offered is refused.
    let r = rig("", "firefox", web("login.example.org", FieldKind::Text)).await;
    let _sheet = answer(&r.core, "personal:3|password");
    assert!(r.core.fill().await.is_err());

    let r = rig("[fill]\nenable = false\n", "firefox", Focused::default()).await;
    assert!(r.core.fill().await.is_err());
}

#[spectra_rt::test]
async fn the_window_must_keep_the_focus() {
    let r = rig(
        "[type]\nenable = true\ndelay_ms = 100\n",
        "org.gnome.Forge",
        Focused::default(),
    )
    .await;
    *r.core.fill_ports.lock().unwrap() = Ports {
        window: Arc::new(FixedWindow(Some(Window {
            address: "0xother".into(),
            class: "org.gnome.Forge".into(),
            pid: 77,
            ..Default::default()
        }))),
        field: Arc::new(FixedField(Focused::default())),
        mods: Arc::new(crate::output::mods::Unknown),
        page: Arc::new(super::page::NoPages),
    };
    let _sheet = answer(&r.core, "personal:2|type");
    let e = spectra_rt::time::timeout(Duration::from_secs(5), r.core.fill())
        .await
        .unwrap()
        .unwrap_err();
    assert!(format!("{e}").contains("window changed"), "{e}");
    assert!(r.keys.0.lock().unwrap().is_empty());
}
