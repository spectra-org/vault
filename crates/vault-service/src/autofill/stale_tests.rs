//! No bubble without its field. Sequences where a
//! stale bubble could appear: a bubble asked for while the sheets app was still
//! connecting, taken down before it went out (the auto-fill), must never
//! show; `totp = "auto"` never shows the code bubble; a field gone ends
//! its bubble for good (a compositor event, the watchdog, the window
//! coming back).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use spectra_rt::sync::broadcast::Receiver;
use spectra_vault_core::protocol::ServerMsg;
use spectra_vault_core::sheet::Sheet;

use super::anchor::WATCHDOG;
use super::atspi::watch::Event;
use super::atspi::wire::{ROLE_ENTRY, ROLE_PASSWORD_TEXT};
use super::bubble_tests::focus_on;
use super::field::{AliveFuture, FieldProbe, Focused, ProbeFuture};
use super::follow_tests::{gone, shown};
use super::tests::{Rig, rig_with};
use super::window::{Window, WindowProbe};

const HOST: Option<&str> = Some("login.example.org");
const ONE: &str = r#"[
 {"id":"1","name":"Example","username":"alice","password":"pw-ex","totp":"JBSWY3DPEHPK3PXP","uris":["https://login.example.org"]}
]"#;

/// Fields that live until `gone` says otherwise.
#[derive(Default)]
struct Fields(Mutex<bool>);

impl FieldProbe for Fields {
    fn focused(&self, _pid: u32) -> ProbeFuture<'_> {
        Box::pin(async { Focused::default() })
    }
    fn alive(&self, _object: &(String, String)) -> AliveFuture<'_> {
        let gone = *self.0.lock().unwrap();
        Box::pin(async move { Some(!gone) })
    }
}

/// The focused window (None: none) and whether its workspace shows.
struct Desk(Mutex<(Option<Window>, bool)>);

impl WindowProbe for Desk {
    fn active(&self) -> Option<Window> {
        self.0.lock().unwrap().0.clone()
    }
    fn visible(&self, address: &str) -> Option<bool> {
        Some(address == "0xabc" && self.0.lock().unwrap().1)
    }
}

fn zen() -> Window {
    Window {
        address: "0xabc".into(),
        class: "zen".into(),
        pid: 77,
        ..Default::default()
    }
}

struct Setup {
    r: Rig,
    fields: Arc<Fields>,
    desk: Arc<Desk>,
}

async fn setup(toml: &str) -> Setup {
    let r = rig_with(
        &format!("[autofill]\nenable = true\n{toml}"),
        "zen",
        Focused::default(),
        &[("personal", ONE, true)],
    )
    .await;
    let fields = Arc::new(Fields::default());
    let desk = Arc::new(Desk(Mutex::new((Some(zen()), true))));
    {
        let mut p = r.core.fill_ports.lock().unwrap();
        p.field = fields.clone();
        p.window = desk.clone();
    }
    Setup { r, fields, desk }
}

fn code_field(n: u32, code_like: bool) -> Event {
    let mut ev = focus_on(n, ROLE_ENTRY, false, HOST);
    if let Event::Focus(f) = &mut ev {
        f.code_like = code_like;
    }
    ev
}

async fn typed(r: &Rig, n: usize) -> Vec<String> {
    for _ in 0..150 {
        if r.keys.0.lock().unwrap().len() >= n {
            break;
        }
        spectra_rt::time::sleep(Duration::from_millis(20)).await;
    }
    r.keys.0.lock().unwrap().clone()
}

fn is_code(s: &str) -> bool {
    s.len() == 6 && s.chars().all(|c| c.is_ascii_digit())
}

/// Every bubble shown within `ms` is also taken down again.
async fn none_left(rx: &mut Receiver<ServerMsg>, ms: u64) -> Vec<u64> {
    let mut up = Vec::new();
    let _ = spectra_rt::time::timeout(Duration::from_millis(ms), async {
        loop {
            match rx.recv().await {
                Ok(ServerMsg::Sheet { id, .. }) => up.push(id),
                Ok(ServerMsg::SheetGone { id }) => up.retain(|i| *i != id),
                _ => {}
            }
        }
    })
    .await;
    up
}

/// The user's sequence: login filled, the code page's field (its name not
/// read yet, then read), the code typed by itself, while the sheets app
/// was still connecting. No bubble may come up after it.
#[spectra_rt::test]
async fn the_auto_code_fill_leaves_no_bubble_behind() {
    let s = setup("").await;
    let r = &s.r;
    // No sheets app yet: bubbles wait for it to connect.
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    assert!(r.core.autofill_key().await);
    assert_eq!(typed(r, 1).await, ["pw-ex"]);
    // The code page: the field before and after the page named it.
    r.core.autofill_event(code_field(3, false)).await;
    r.core.autofill_event(code_field(3, true)).await;
    let keys = typed(r, 2).await;
    assert!(is_code(&keys[1]), "{keys:?}");
    // The page goes on; a search field there is no code field now.
    r.core.autofill_event(code_field(5, false)).await;
    // The sheets app connects only now.
    let mut rx = r.core.sheets.subscribe();
    assert_eq!(none_left(&mut rx, 1500).await, Vec::<u64>::new());
    assert_eq!(r.keys.0.lock().unwrap().len(), 2, "the code once");
}

/// `totp = "bubble"`: the code bubble asked for while the app connects,
/// then the key types the code: the late bubble never shows.
#[spectra_rt::test]
async fn a_bubble_taken_down_before_it_went_out_never_shows() {
    let s = setup("totp = \"bubble\"\n").await;
    let r = &s.r;
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    assert!(r.core.autofill_key().await);
    assert_eq!(typed(r, 1).await, ["pw-ex"]);
    r.core.autofill_event(code_field(3, false)).await;
    assert!(r.core.autofill_key().await);
    assert!(is_code(&typed(r, 2).await[1]));
    let mut rx = r.core.sheets.subscribe();
    assert_eq!(none_left(&mut rx, 1500).await, Vec::<u64>::new());
}

/// `totp = "auto"`: a code-step field that doesn't look like one gets
/// nothing by itself, never the bubble.
#[spectra_rt::test]
async fn auto_never_shows_the_code_bubble() {
    let s = setup("").await;
    let r = &s.r;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the login bubble");
    super::follow_tests::answer(&r.core, id, "personal:1|fill");
    assert_eq!(typed(r, 1).await, ["pw-ex"]);
    super::follow_tests::code_step(&r.core).await;
    r.core.autofill_event(code_field(3, false)).await;
    let next = shown(&mut rx, 800).await;
    assert!(
        !matches!(next, Some((_, Sheet::Autofill { code: Some(_), .. }))),
        "{next:?}"
    );
}

/// The page navigates while the bubble shows (its field destroyed, no
/// focus event): the next compositor event ends it, and it never comes
/// back with the window.
#[spectra_rt::test]
async fn a_destroyed_field_ends_its_bubble_for_good() {
    let s = setup("").await;
    let r = &s.r;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the bubble");
    *s.fields.0.lock().unwrap() = true;
    r.core.autofill_anchor().await;
    assert!(gone(&mut rx, id, 1000).await, "closed");
    r.core.autofill_window().await;
    assert!(shown(&mut rx, 500).await.is_none(), "not back");
    assert!(!r.core.autofill_key().await, "no fill key target either");
}

/// A workspace switch hides it; the field goes meanwhile; back on the
/// workspace: no bubble (it never floats free).
#[spectra_rt::test]
async fn a_stale_field_does_not_come_back_after_a_workspace_switch() {
    let s = setup("").await;
    let r = &s.r;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the bubble");
    *s.desk.0.lock().unwrap() = (None, false);
    r.core.autofill_window().await;
    assert!(gone(&mut rx, id, 1000).await, "hidden on the switch");
    *s.fields.0.lock().unwrap() = true;
    *s.desk.0.lock().unwrap() = (Some(zen()), true);
    r.core.autofill_window().await;
    assert!(
        shown(&mut rx, 500).await.is_none(),
        "not back without its field"
    );
}

/// No event at all after the field went: the one-shot watchdog ends it.
#[spectra_rt::test]
async fn the_watchdog_closes_a_bubble_whose_field_went_quietly() {
    let s = setup("").await;
    let r = &s.r;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(1, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, _) = shown(&mut rx, 2000).await.expect("the bubble");
    *s.fields.0.lock().unwrap() = true;
    let ms = u64::try_from(WATCHDOG.as_millis()).unwrap() + 1500;
    assert!(gone(&mut rx, id, ms).await, "closed by the watchdog");
}

/// Off, or `trigger = "key"`: no focus listener runs.
#[test]
fn only_focus_triggered_autofill_watches() {
    let cfg = |t: &str| spectra_vault_core::config::parse_vault_toml(t).unwrap();
    assert!(!super::watches(&cfg("")), "off by default");
    assert!(super::watches(&cfg("[autofill]\nenable = true\n")));
    assert!(!super::watches(&cfg(
        "[autofill]\nenable = true\ntrigger = \"key\"\n"
    )));
    assert!(!super::watches(&cfg(
        "enable = false\n[autofill]\nenable = true\n"
    )));
}
