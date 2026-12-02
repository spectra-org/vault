//! The browser extension's wire types (115): what its vault part tells the
//! service (client "browser", through `spectra-browser-host`) and the fills
//! the service sends back. The extension is only a sensor and an actuator:
//! it reports the focused login field and caught sign-ins, and fills what
//! the service sends, nothing else. Tabs and frames are the browser's ids,
//! set by the extension's background (never by the page); `field` is a
//! random token the content script gave the element.

use serde::{Deserialize, Serialize};

/// One field of one frame of one tab.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FieldRef {
    pub tab: i64,
    pub frame: i64,
    pub field: String,
}

/// What kind of login field the page says it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    #[default]
    Username,
    Password,
    /// `autocomplete="new-password"` (sign-up, change password).
    NewPassword,
    /// `autocomplete="one-time-code"` or named like one.
    Code,
}

/// A login field got the focus.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldReport {
    #[serde(flatten)]
    pub at: FieldRef,
    /// The frame's origin (`https://login.example.org`; an iframe's own).
    pub origin: String,
    /// The frame's path, no query or fragment.
    #[serde(default)]
    pub path: String,
    pub kind: FieldKind,
}

/// A sign-in the page submitted (form submit, Enter, the submit button).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submitted {
    pub tab: i64,
    pub frame: i64,
    pub origin: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub username: String,
    pub password: String,
}

/// Service → extension: fill this into the field `at`, only if it still has
/// the focus in the active tab of the focused window and its frame still
/// has `origin`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fill {
    #[serde(flatten)]
    pub at: FieldRef,
    pub origin: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Submit the form after filling.
    #[serde(default)]
    pub submit: bool,
}

/// The host of an origin without its port (`https://A.b:8443` → `a.b`;
/// the port stays in the address the URI rules compare).
pub fn origin_host(origin: &str) -> Option<String> {
    let rest = origin.split_once("://")?.1;
    let auth = rest.split('/').next()?;
    let host = match auth.strip_prefix('[') {
        Some(v6) => format!("[{}]", v6.split(']').next()?),
        None => auth.split(':').next()?.to_string(),
    };
    (!host.is_empty() && host != "[]").then(|| host.to_lowercase())
}

/// Only web origins fill or save (no `file:`, `about:`, extension pages).
pub fn web_origin(origin: &str) -> bool {
    (origin.starts_with("https://") || origin.starts_with("http://"))
        && origin_host(origin).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{ClientMsg, ServerMsg, line};

    #[test]
    fn wire_shapes() {
        let m: ClientMsg = serde_json::from_str(
            r#"{"type":"browser_focus","tab":3,"frame":0,"field":"f1","origin":"https://login.example.org","path":"/","kind":"password"}"#,
        )
        .unwrap();
        let ClientMsg::BrowserFocus { field } = m else {
            panic!("{m:?}")
        };
        assert_eq!(field.kind, FieldKind::Password);
        assert_eq!(field.at.tab, 3);
        let m: ClientMsg =
            serde_json::from_str(r#"{"type":"browser_blur","tab":3,"frame":0,"field":"f1"}"#)
                .unwrap();
        assert!(matches!(m, ClientMsg::BrowserBlur { .. }));
        let m: ClientMsg = serde_json::from_str(
            r#"{"type":"browser_submit","tab":3,"frame":0,"origin":"https://x.org","username":"a","password":"p"}"#,
        )
        .unwrap();
        assert!(matches!(m, ClientMsg::BrowserSubmit { ref login } if login.password == "p"));
        let s = line(&ServerMsg::BrowserFill {
            req: 4,
            fill: Fill {
                at: FieldRef {
                    tab: 3,
                    frame: 0,
                    field: "f1".into(),
                },
                origin: "https://x.org".into(),
                password: Some("pw".into()),
                ..Default::default()
            },
        });
        assert_eq!(
            s,
            "{\"type\":\"browser_fill\",\"req\":4,\"tab\":3,\"frame\":0,\"field\":\"f1\",\"origin\":\"https://x.org\",\"password\":\"pw\",\"submit\":false}\n"
        );
    }

    #[test]
    fn origins() {
        assert_eq!(
            origin_host("https://Login.Example.org").as_deref(),
            Some("login.example.org")
        );
        assert_eq!(origin_host("http://a.b:8443").as_deref(), Some("a.b"));
        assert_eq!(origin_host("http://[::1]:80").as_deref(), Some("[::1]"));
        assert!(web_origin("https://x.org"));
        assert!(!web_origin("file:///tmp/x.html"));
        assert!(!web_origin("moz-extension://abc"));
        assert!(!web_origin("null"));
    }
}
