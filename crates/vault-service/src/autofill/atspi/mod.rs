//! Adapter `AtSpi` for `FieldProbe`: asks the accessibility bus, on demand
//! only (no listener runs between fills), what has the focus in the app of
//! a given process: its address comes from `AT_SPI_BUS_ADDRESS` or
//! `org.a11y.Bus.GetAddress` on the session bus; the app is the registry's
//! child whose bus peer has that pid; the focused object comes from the
//! app's `Collection` (GTK3, Qt, Firefox, Chromium) or a bounded walk
//! (GTK4 has no Collection). The whole probe has a budget (150 ms): past
//! it, or on any error, the answer is "unknown". Plain zbus calls: the
//! `atspi` crate would bring a second zbus major.
//!
//! Read: roles, states and a document's address attribute (`DocURL`,
//! `URI`), of which the host and the address without query and fragment
//! are kept (in memory, for the logins' URI rules). Never names, text or
//! titles.
//! `SPECTRA_VAULT_DEBUG=1` (or `SPECTRA_VAULT_FILL_DEBUG=1`) logs what was
//! found (kind, host or not).

pub(crate) mod connect;
pub mod watch;
pub(crate) mod wire;

#[cfg(test)]
mod firefox_live_tests;
#[cfg(test)]
mod live_tests;
#[cfg(test)]
mod qute_live_tests;
#[cfg(test)]
mod startup_tests;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde::de::DeserializeOwned;
use zbus::zvariant::{DynamicType, Type};
use zbus::{Connection, OwnedObjectPath, OwnedVariant};

use super::field::{AliveFuture, ExtentsFuture, FieldKind, FieldProbe, Focused, ProbeFuture};
use wire::*;

/// An accessible: (bus name, object path).
pub(crate) type Obj = (String, OwnedObjectPath);

/// Nodes a walk looks at, at most.
const WALK_LIMIT: usize = 4000;
/// Parents climbed looking for the document.
const UP_LIMIT: usize = 40;

pub struct AtSpi {
    pub budget: Duration,
}

impl Default for AtSpi {
    fn default() -> Self {
        Self {
            budget: Duration::from_millis(150),
        }
    }
}

pub(crate) fn debug() -> bool {
    ["SPECTRA_VAULT_DEBUG", "SPECTRA_VAULT_FILL_DEBUG"]
        .iter()
        .any(|k| std::env::var_os(k).is_some_and(|v| v == "1"))
}

impl FieldProbe for AtSpi {
    fn focused(&self, pid: u32) -> ProbeFuture<'_> {
        let budget = self.budget;
        Box::pin(async move {
            let t = Instant::now();
            let r = spectra_rt::time::timeout(budget, probe(pid, t + budget)).await;
            let f = match r {
                Ok(Ok(f)) => f,
                Ok(Err(e)) => {
                    if debug() {
                        eprintln!("vault: fill: at-spi: {e:#}");
                    }
                    Focused::default()
                }
                Err(_) => {
                    if debug() {
                        eprintln!("vault: fill: at-spi: no answer in {budget:?}");
                    }
                    Focused::default()
                }
            };
            if debug() {
                eprintln!(
                    "vault: fill: at-spi: {:?}, page host {} ({:?})",
                    f.kind,
                    if f.host.is_some() { "known" } else { "unknown" },
                    t.elapsed()
                );
            }
            f
        })
    }

    fn alive(&self, object: &(String, String)) -> AliveFuture<'_> {
        let ask = object_state(object.clone(), self.budget);
        Box::pin(async move {
            ask.await
                .map(|st| st.is_some_and(|st| !has_state(&st, STATE_DEFUNCT)))
        })
    }

    fn holds_focus(&self, object: &(String, String)) -> AliveFuture<'_> {
        let ask = object_state(object.clone(), self.budget);
        Box::pin(async move {
            ask.await.map(|st| {
                st.is_some_and(|st| has_state(&st, STATE_FOCUSED) && !has_state(&st, STATE_DEFUNCT))
            })
        })
    }

    fn extents(&self, object: &(String, String)) -> ExtentsFuture<'_> {
        let (name, path) = object.clone();
        let budget = self.budget;
        Box::pin(async move {
            let ask = async {
                let c = connect::connect().await.ok()?;
                call(
                    &c,
                    &name,
                    &path,
                    watch::COMPONENT,
                    "GetExtents",
                    &(watch::COORD_WINDOW,),
                )
                .await
                .ok()
            };
            spectra_rt::time::timeout(budget, ask).await.ok().flatten()
        })
    }
}

/// An object's state set: Some(None) when the app says it has no such
/// object (any more); None: no answer within `budget`.
async fn object_state(object: (String, String), budget: Duration) -> Option<Option<Vec<u32>>> {
    let (name, path) = object;
    let ask = async {
        let c = connect::connect().await.ok()?;
        let r: zbus::Result<Vec<u32>> = call(&c, &name, &path, ACCESSIBLE, "GetState", &()).await;
        match r {
            Ok(st) => Some(Some(st)),
            Err(zbus::Error::MethodError(..)) => Some(None),
            Err(_) => None,
        }
    };
    spectra_rt::time::timeout(budget, ask).await.ok().flatten()
}

pub(crate) async fn call<B, R>(
    c: &Connection,
    dest: &str,
    path: &str,
    iface: &str,
    method: &str,
    body: &B,
) -> zbus::Result<R>
where
    B: Serialize + DynamicType,
    R: DeserializeOwned + Type,
{
    let m = c
        .call_method(Some(dest), path, Some(iface), method, body)
        .await?;
    m.body().deserialize::<R>()
}

/// The accessibility bus's address, asked on the session bus.
pub(crate) async fn bus_address_asked() -> anyhow::Result<String> {
    let s = Connection::session().await?;
    let a: String = call(
        &s,
        "org.a11y.Bus",
        "/org/a11y/bus",
        "org.a11y.Bus",
        "GetAddress",
        &(),
    )
    .await?;
    anyhow::ensure!(!a.is_empty(), "the accessibility bus has no address");
    Ok(a)
}

async fn probe(pid: u32, until: Instant) -> anyhow::Result<Focused> {
    let c = connect::connect().await?;
    let apps: Vec<Obj> = call(&c, REGISTRY, ROOT, ACCESSIBLE, "GetChildren", &()).await?;
    let mut best: Option<(FieldKind, Obj)> = None;
    for (name, path) in apps {
        if app_pid(&c, &name).await != Some(pid) {
            continue;
        }
        for o in focused_in(&c, &name, path.as_str(), until).await {
            let k = classify(&c, &o).await;
            if best.as_ref().is_none_or(|(b, _)| rank(k) > rank(*b)) {
                best = Some((k, o));
            }
        }
    }
    let Some((kind, obj)) = best else {
        anyhow::bail!("no focused object in the app of pid {pid}");
    };
    let (host, url) = match kind {
        FieldKind::Password | FieldKind::Text => page_of(&c, &obj).await.unzip(),
        _ => (None, None),
    };
    Ok(Focused { kind, host, url })
}

pub(crate) async fn app_pid(c: &Connection, name: &str) -> Option<u32> {
    call(
        c,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "GetConnectionUnixProcessID",
        &(name,),
    )
    .await
    .ok()
}

/// The app's focused objects: its Collection, else a bounded walk.
async fn focused_in(c: &Connection, name: &str, root: &str, until: Instant) -> Vec<Obj> {
    let rule = (
        state_set(STATE_FOCUSED),
        MATCH_ALL,
        HashMap::<String, String>::new(),
        MATCH_ALL,
        Vec::<i32>::new(),
        MATCH_ALL,
        Vec::<String>::new(),
        MATCH_ALL,
        false,
    );
    let r: zbus::Result<Vec<Obj>> = call(
        c,
        name,
        root,
        COLLECTION,
        "GetMatches",
        &(rule, SORT_CANONICAL, 5i32, true),
    )
    .await;
    match r {
        Ok(v) if !v.is_empty() => v,
        _ => walk(c, name, root, until).await,
    }
}

/// Breadth first from the app's root for focused objects.
async fn walk(c: &Connection, name: &str, root: &str, until: Instant) -> Vec<Obj> {
    let mut queue: std::collections::VecDeque<Obj> = std::collections::VecDeque::new();
    if let Ok(p) = OwnedObjectPath::try_from(root) {
        queue.push_back((name.to_string(), p));
    }
    let (mut seen, mut found) = (0, Vec::new());
    while let Some(o) = queue.pop_front() {
        seen += 1;
        if seen > WALK_LIMIT || Instant::now() > until {
            break;
        }
        let p = o.1.as_str();
        let states: Vec<u32> = call(c, &o.0, p, ACCESSIBLE, "GetState", &())
            .await
            .unwrap_or_default();
        if has_state(&states, STATE_FOCUSED) {
            found.push(o.clone());
        }
        let kids: Vec<Obj> = call(c, &o.0, p, ACCESSIBLE, "GetChildren", &())
            .await
            .unwrap_or_default();
        queue.extend(kids);
    }
    found
}

pub(crate) async fn role(c: &Connection, o: &Obj) -> Option<u32> {
    call(c, &o.0, o.1.as_str(), ACCESSIBLE, "GetRole", &())
        .await
        .ok()
}

async fn classify(c: &Connection, o: &Obj) -> FieldKind {
    let Some(r) = role(c, o).await else {
        return FieldKind::Unknown;
    };
    let states: Vec<u32> = call(c, &o.0, o.1.as_str(), ACCESSIBLE, "GetState", &())
        .await
        .unwrap_or_default();
    kind(r, &states)
}

async fn doc_page(c: &Connection, o: &Obj) -> Option<(String, String)> {
    let attrs: HashMap<String, String> =
        call(c, &o.0, o.1.as_str(), DOCUMENT, "GetAttributes", &())
            .await
            .ok()?;
    page(&attrs)
}

pub(crate) async fn parent(c: &Connection, o: &Obj) -> Option<Obj> {
    let v: OwnedVariant = call(
        c,
        &o.0,
        o.1.as_str(),
        "org.freedesktop.DBus.Properties",
        "Get",
        &(ACCESSIBLE, "Parent"),
    )
    .await
    .ok()?;
    let p = Obj::try_from(v).ok()?;
    (p.1.as_str() != "/org/a11y/atspi/null" && !p.0.is_empty()).then_some(p)
}

/// The page (host, address) of the document `o` sits in: Chromium answers on every
/// node, Firefox on the document (`document web`) above the field.
pub(crate) async fn page_of(c: &Connection, o: &Obj) -> Option<(String, String)> {
    if let Some(h) = doc_page(c, o).await {
        return Some(h);
    }
    let mut cur = o.clone();
    for _ in 0..UP_LIMIT {
        cur = parent(c, &cur).await?;
        if role(c, &cur).await.is_some_and(is_document) {
            return doc_page(c, &cur).await;
        }
    }
    None
}
