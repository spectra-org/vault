//! The focus watcher: listens on the accessibility bus
//! for `object:state-changed:focused` (registered with the registry, so
//! apps send it), and for each focused object reads what the bubble needs:
//! the role and states (a login field or not), whether a password field
//! sits nearby (siblings and cousins, bounded), the page host of a web
//! document, the field's extents in window coordinates, and the app's pid.
//! Never a field's text, name or a title. Reconnects while the bus is away
//! (backing off to 5 s) and registers again when the registry (re)starts.
//! `SPECTRA_VAULT_DEBUG=1` logs each event's kind.

use std::collections::VecDeque;
use std::time::Duration;

use spectra_rt::stream::StreamExt;
use zbus::{Connection, MatchRule, MessageStream, OwnedObjectPath};

use super::connect::{backoff, clear_once, connect, log_once};
use super::wire::{ACCESSIBLE, ROLE_PASSWORD_TEXT, has_state};
use super::{Obj, app_pid, call, debug, page_of, role};

pub const COMPONENT: &str = "org.a11y.atspi.Component";
const REGISTRY_PATH: &str = "/org/a11y/atspi/registry";
const REGISTRY_IFACE: &str = "org.a11y.atspi.Registry";
const EVENT: &str = "object:state-changed:focused";
/// ATSPI_COORD_TYPE_WINDOW: relative to the toplevel (Wayland has no
/// global coordinates for clients).
pub(crate) const COORD_WINDOW: u32 = 1;
/// Nodes looked at for a password field near the focused one.
const NEAR_LIMIT: usize = 120;

/// What the watcher found at a focus change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub pid: u32,
    pub role: u32,
    pub states: Vec<u32>,
    pub password_near: bool,
    pub host: Option<String>,
    /// The page's address without query and fragment (the URI rules).
    pub url: Option<String>,
    /// x, y, w, h in the window's coordinates.
    pub extents: (i32, i32, i32, i32),
    /// The object (bus name, path), to match its blur.
    pub object: (String, String),
    /// A one-line field that looks like a one-time-code field (its name,
    /// description or attributes say so; only this answer is kept).
    pub code_like: bool,
}

/// One event: an object got the focus (`Some`), or `object` lost it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Focus(Box<Focus>),
    Blur((String, String)),
}

/// Runs until `tx` closes: connect, register, listen; again after a
/// short wait while the bus is away (quick at a session's start).
pub async fn run(tx: spectra_rt::sync::mpsc::UnboundedSender<Event>) {
    run_at(tx, None).await
}

/// `run` on the bus at `address` (tests); None: the session's.
pub async fn run_at(tx: spectra_rt::sync::mpsc::UnboundedSender<Event>, address: Option<String>) {
    let mut tries = 0;
    loop {
        let started = std::time::Instant::now();
        match listen(&tx, address.as_deref()).await {
            Ok(()) => return,
            Err(e) => log_once(
                "bus",
                &format!("no accessibility bus yet ({e:#}); trying again"),
            ),
        }
        if tx.is_closed() {
            return;
        }
        // Up a while: a new outage starts quick again.
        if started.elapsed() > Duration::from_secs(10) {
            tries = 0;
        }
        spectra_rt::time::sleep(backoff(tries)).await;
        tries += 1;
    }
}

/// Asks the registry to have apps send focus events. False: no registry
/// (yet).
async fn register(c: &Connection) -> bool {
    // at-spi2-core >= 2.46 takes (event, properties, app); older (event).
    let new: zbus::Result<()> = call(
        c,
        super::wire::REGISTRY,
        REGISTRY_PATH,
        REGISTRY_IFACE,
        "RegisterEvent",
        &(EVENT, Vec::<String>::new(), ""),
    )
    .await;
    if new.is_ok() {
        return true;
    }
    let old: zbus::Result<()> = call(
        c,
        super::wire::REGISTRY,
        REGISTRY_PATH,
        REGISTRY_IFACE,
        "RegisterEvent",
        &(EVENT,),
    )
    .await;
    old.is_ok()
}

async fn listen(
    tx: &spectra_rt::sync::mpsc::UnboundedSender<Event>,
    address: Option<&str>,
) -> anyhow::Result<()> {
    let c = match address {
        Some(a) => zbus::connection::Builder::address(a).build().await?,
        None => connect().await?,
    };
    clear_once("bus");
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface("org.a11y.atspi.Event.Object")
        .member("StateChanged")
        .arg(0, "focused")
        .build()?;
    let mut stream =
        MessageStream::for_match_rule(rule, &c, std::num::NonZeroUsize::new(64)).await?;
    // A registry that starts (or restarts) later has none of our
    // registrations: register again whenever it gets a new owner.
    let owner_rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender("org.freedesktop.DBus")
        .interface("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg(0, super::wire::REGISTRY)
        .build()?;
    let mut owners =
        MessageStream::for_match_rule(owner_rule, &c, std::num::NonZeroUsize::new(8)).await?;
    let mut registered = register(&c).await;
    let mut tries = 0;
    if registered {
        if debug() {
            eprintln!("vault: autofill: listening on the accessibility bus");
        }
    } else {
        log_once(
            "registry",
            "the accessibility registry does not answer yet; trying again",
        );
    }
    loop {
        spectra_rt::select! {
            m = stream.next() => {
                let Some(m) = m else { break };
                let Ok(m) = m else { continue };
                let Some(ev) = event(&c, &m).await else { continue };
                if tx.send(ev).is_err() {
                    return Ok(());
                }
            },
            Some(_) = owners.next() => {
                registered = register(&c).await;
                if debug() {
                    eprintln!("vault: autofill: the registry came (back): registered {registered}");
                }
            },
            () = spectra_rt::time::sleep(backoff(tries)), if !registered => {
                tries += 1;
                registered = register(&c).await;
                if registered {
                    clear_once("registry");
                    if debug() {
                        eprintln!("vault: autofill: registered with the accessibility registry");
                    }
                }
            },
        }
    }
    anyhow::bail!("the accessibility bus went away")
}

/// One `StateChanged focused` signal as an event (None: unreadable).
async fn event(c: &Connection, m: &zbus::Message) -> Option<Event> {
    let h = m.header();
    let (Some(sender), Some(path)) = (h.sender(), h.path()) else {
        return None;
    };
    let obj: Obj = (sender.to_string(), OwnedObjectPath::from(path.to_owned()));
    let body = m.body();
    let s = body.deserialize::<zbus::Structure>().ok()?;
    let detail1 = s
        .fields()
        .get(1)
        .and_then(|f| i32::try_from(f).ok())
        .unwrap_or(0);
    let ev = if detail1 == 1 {
        // An object gone before it could be read is still a focus move:
        // as no field, it ends a bubble elsewhere.
        let o = (obj.0.clone(), obj.1.to_string());
        let f = read(c, &obj)
            .await
            .unwrap_or_else(|| not_a_field(o, 0, Vec::new()));
        Event::Focus(Box::new(f))
    } else {
        Event::Blur((obj.0.clone(), obj.1.to_string()))
    };
    if debug() {
        match &ev {
            Event::Focus(f) => eprintln!(
                "vault: autofill: focus role {} password near {} host {} extents {:?}",
                f.role,
                f.password_near,
                if f.host.is_some() { "known" } else { "unknown" },
                f.extents
            ),
            Event::Blur(_) => eprintln!("vault: autofill: blur"),
        }
    }
    Some(ev)
}

async fn states(c: &Connection, o: &Obj) -> Vec<u32> {
    call(c, &o.0, o.1.as_str(), ACCESSIBLE, "GetState", &())
        .await
        .unwrap_or_default()
}

async fn children(c: &Connection, o: &Obj) -> Vec<Obj> {
    call(c, &o.0, o.1.as_str(), ACCESSIBLE, "GetChildren", &())
        .await
        .unwrap_or_default()
}

/// A password field among the focused one's relatives: the subtrees of
/// its parent and grandparent (where a form keeps them), bounded.
async fn password_near(c: &Connection, o: &Obj) -> bool {
    let mut top = o.clone();
    for _ in 0..3 {
        match super::parent(c, &top).await {
            Some(p) => top = p,
            None => break,
        }
    }
    let mut queue: VecDeque<(Obj, u8)> = VecDeque::from([(top, 0)]);
    let mut seen = 0;
    while let Some((n, depth)) = queue.pop_front() {
        seen += 1;
        if seen > NEAR_LIMIT {
            break;
        }
        if n != *o && role(c, &n).await == Some(ROLE_PASSWORD_TEXT) {
            return true;
        }
        if depth < 5 {
            queue.extend(children(c, &n).await.into_iter().map(|k| (k, depth + 1)));
        }
    }
    false
}

/// A focus on something that is no login field (pid 0: never a target).
fn not_a_field(object: (String, String), role: u32, states: Vec<u32>) -> Focus {
    Focus {
        pid: 0,
        role,
        states,
        password_near: false,
        host: None,
        url: None,
        extents: (0, 0, 0, 0),
        object,
        code_like: false,
    }
}

async fn read(c: &Connection, o: &Obj) -> Option<Focus> {
    let r = role(c, o).await?;
    let st = states(c, o).await;
    // Only fields can be login fields; the rest need no more questions.
    let field = r == ROLE_PASSWORD_TEXT || crate::autofill::classify::one_line(r, &st);
    if !field || !has_state(&st, super::wire::STATE_FOCUSED) {
        return Some(not_a_field((o.0.clone(), o.1.to_string()), r, st));
    }
    let near = r == ROLE_PASSWORD_TEXT || password_near(c, o).await;
    let code_like = !near && looks_like_code(c, o).await;
    let extents: (i32, i32, i32, i32) = call(
        c,
        &o.0,
        o.1.as_str(),
        COMPONENT,
        "GetExtents",
        &(COORD_WINDOW,),
    )
    .await
    .unwrap_or((0, 0, 0, 0));
    let (host, url) = page_of(c, o).await.unzip();
    Some(Focus {
        pid: app_pid(c, &o.0).await.unwrap_or(0),
        role: r,
        states: st,
        password_near: near,
        host,
        url,
        extents,
        object: (o.0.clone(), o.1.to_string()),
        code_like,
    })
}

/// A one-time-code field? Its name, description and attribute values
/// (id, placeholder, autocomplete…) go through `classify::code_like` and
/// are dropped right here.
async fn looks_like_code(c: &Connection, o: &Obj) -> bool {
    let prop = |name: &'static str| async move {
        let v: zbus::Result<zbus::OwnedVariant> = call(
            c,
            &o.0,
            o.1.as_str(),
            "org.freedesktop.DBus.Properties",
            "Get",
            &(ACCESSIBLE, name),
        )
        .await;
        v.ok()
            .and_then(|v| String::try_from(v).ok())
            .unwrap_or_default()
    };
    let name = prop("Name").await;
    let description = prop("Description").await;
    let attrs: std::collections::HashMap<String, String> =
        call(c, &o.0, o.1.as_str(), ACCESSIBLE, "GetAttributes", &())
            .await
            .unwrap_or_default();
    let texts = [name.as_str(), description.as_str()]
        .into_iter()
        .chain(attrs.values().map(String::as_str));
    crate::autofill::classify::code_like(texts)
}
