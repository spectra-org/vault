//! Where a message goes. Extension → host: `{"module": m, "type": …}`;
//! `core` is the host's own (hello), every other module has a route to its
//! service (today `vault`: the vault socket, the line without `module`).
//! Service → extension: the service's line with its `module` added. The
//! host reads only `module` and `type`; it relays bytes, logs no content.

use serde_json::{Map, Value, json};

/// The extension ↔ host protocol version (browser/docs/protocol.md).
pub const VERSION: u64 = 1;

/// The modules the host has a route to a service for.
pub const MODULES: &[&str] = &["vault"];

/// The host's own modules: it sends, the extension never routes to them
/// (`theme`: the toolbar icon, `theme.rs`).
pub const OWN: &[&str] = &["theme"];

#[derive(Debug, PartialEq)]
pub enum Route {
    /// A line for module `m`'s service (newline included).
    Service(&'static str, String),
    /// An answer back to the extension.
    Reply(Value),
    /// Dropped (`why` for the log, never the content).
    Drop(&'static str),
}

/// The host's hello: its version and modules.
pub fn hello() -> Value {
    let modules = [MODULES, OWN].concat();
    json!({"module": "core", "type": "hello", "version": VERSION, "host": env!("CARGO_PKG_VERSION"), "modules": modules})
}

/// One message from the extension.
pub fn from_extension(raw: &[u8]) -> Route {
    let Ok(Value::Object(mut m)) = serde_json::from_slice::<Value>(raw) else {
        return Route::Drop("not a JSON object");
    };
    let module = match m.remove("module") {
        Some(Value::String(s)) => s,
        _ => return Route::Drop("no module"),
    };
    if module == "core" {
        return core(&m);
    }
    match MODULES.iter().find(|n| **n == module) {
        Some(n) => {
            let mut line = Value::Object(m).to_string();
            line.push('\n');
            Route::Service(n, line)
        }
        None => Route::Drop("a module the host has no route for"),
    }
}

fn core(m: &Map<String, Value>) -> Route {
    match m.get("type").and_then(Value::as_str) {
        Some("hello") => match m.get("version").and_then(Value::as_u64) {
            Some(VERSION) => Route::Reply(hello()),
            _ => Route::Reply(json!({
                "module": "core", "type": "error", "error": "version",
                "version": VERSION,
            })),
        },
        _ => Route::Drop("an unknown core message"),
    }
}

/// One line from module `module`'s service, for the extension.
pub fn from_service(module: &str, line: &str) -> Option<Value> {
    let Ok(Value::Object(mut m)) = serde_json::from_str::<Value>(line) else {
        return None;
    };
    m.insert("module".into(), Value::String(module.into()));
    Some(Value::Object(m))
}

/// The service is reachable or not.
pub fn status(module: &str, up: bool) -> Value {
    json!({"module": module, "type": if up { "up" } else { "down" }})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_messages() {
        let r = from_extension(
            br#"{"module":"vault","type":"browser_blur","tab":1,"frame":0,"field":"f"}"#,
        );
        let Route::Service("vault", line) = r else {
            panic!("{r:?}")
        };
        assert!(line.ends_with('\n') && !line.contains("module"));
        assert!(line.contains(r#""type":"browser_blur""#));
        assert_eq!(
            from_extension(br#"{"module":"core","type":"hello","version":1}"#),
            Route::Reply(hello())
        );
        let Route::Reply(e) = from_extension(br#"{"module":"core","type":"hello","version":2}"#)
        else {
            panic!()
        };
        assert_eq!(e["error"], "version");
        assert!(matches!(
            from_extension(br#"{"module":"theme","type":"x"}"#),
            Route::Drop(_)
        ));
        assert!(matches!(from_extension(br#"{"type":"x"}"#), Route::Drop(_)));
        assert!(matches!(from_extension(b"[1]"), Route::Drop(_)));
        assert!(matches!(from_extension(b"nope"), Route::Drop(_)));
    }

    #[test]
    fn service_lines() {
        let v = from_service("vault", r#"{"type":"browser_fill","req":1}"#).unwrap();
        assert_eq!(
            (v["module"].as_str(), v["req"].as_u64()),
            (Some("vault"), Some(1))
        );
        assert!(from_service("vault", "garbage").is_none());
        assert_eq!(status("vault", false)["type"], "down");
    }
}
