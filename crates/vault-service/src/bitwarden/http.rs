//! The Bitwarden HTTP API (105), blocking (callers run it on the blocking
//! pool). Self-hosted servers and Vaultwarden: `<url>/identity`,
//! `<url>/api`; bitwarden.com and .eu: their identity and api hosts.
//! Every status is a reply (the caller decides); nothing here logs a body.

use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use serde_json::Value;

const CLIENT_VERSION: &str = "2026.11.0";
/// LinuxDesktop in Bitwarden's DeviceType.
pub const DEVICE_TYPE: &str = "8";
pub const CLIENT_ID: &str = "desktop";

#[derive(Clone)]
pub struct Api {
    agent: ureq::Agent,
    identity: String,
    api: String,
}

/// Checks a server URL: https, or http to localhost only.
pub fn check_server(url: &str) -> anyhow::Result<String> {
    let u = url.trim().trim_end_matches('/');
    let (scheme, rest) = u
        .split_once("://")
        .ok_or_else(|| anyhow!("server: not a URL: {u}"))?;
    let host = rest.split(['/', ':']).next().unwrap_or("");
    let local = matches!(host, "localhost" | "127.0.0.1" | "[::1]");
    match scheme {
        "https" => {}
        "http" if local => {}
        _ => bail!("server: https only (http only to localhost): {u}"),
    }
    if host.is_empty() {
        bail!("server: no host in {u}");
    }
    Ok(u.to_string())
}

/// The host part of a server URL (for display).
pub fn server_host(url: &str) -> String {
    url.split_once("://")
        .map_or(url, |(_, r)| r)
        .split(['/', ':'])
        .next()
        .unwrap_or("")
        .to_string()
}

impl Api {
    pub fn new(server: &str) -> anyhow::Result<Self> {
        let base = check_server(server)?;
        let host = server_host(&base);
        let (identity, api) = match host.as_str() {
            "bitwarden.com" | "vault.bitwarden.com" => (
                "https://identity.bitwarden.com".to_string(),
                "https://api.bitwarden.com".to_string(),
            ),
            "bitwarden.eu" | "vault.bitwarden.eu" => (
                "https://identity.bitwarden.eu".to_string(),
                "https://api.bitwarden.eu".to_string(),
            ),
            _ => (format!("{base}/identity"), format!("{base}/api")),
        };
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .http_status_as_error(false)
            .user_agent("Spectra vault")
            .build();
        Ok(Self {
            agent: ureq::Agent::from(config),
            identity,
            api,
        })
    }

    fn reply(
        r: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> anyhow::Result<(u16, Value)> {
        let mut r = r.map_err(|e| anyhow!("network: {e}"))?;
        let status = r.status().as_u16();
        let text = r.body_mut().read_to_string().unwrap_or_default();
        let v = if text.trim().is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or(Value::String(text))
        };
        Ok((status, v))
    }

    pub fn identity_form(&self, path: &str, form: &[(&str, &str)]) -> anyhow::Result<(u16, Value)> {
        let r = self
            .agent
            .post(format!("{}{path}", self.identity))
            .header("Bitwarden-Client-Name", CLIENT_ID)
            .header("Bitwarden-Client-Version", CLIENT_VERSION)
            .header("Device-Type", DEVICE_TYPE)
            .send_form(form.iter().copied());
        Self::reply(r)
    }

    pub fn identity_json(&self, path: &str, body: &Value) -> anyhow::Result<(u16, Value)> {
        let r = self
            .agent
            .post(format!("{}{path}", self.identity))
            .header("Bitwarden-Client-Version", CLIENT_VERSION)
            .send_json(body);
        Self::reply(r)
    }

    /// `GET <api><path>` with a bearer token.
    pub fn get(&self, path: &str, token: &str) -> anyhow::Result<(u16, Value)> {
        let r = self
            .agent
            .get(format!("{}{path}", self.api))
            .header("Authorization", format!("Bearer {token}"))
            .header("Bitwarden-Client-Name", CLIENT_ID)
            .header("Bitwarden-Client-Version", CLIENT_VERSION)
            .header("Device-Type", DEVICE_TYPE)
            .call();
        Self::reply(r)
    }

    /// `POST`/`PUT <api><path>` with JSON; `token` empty: none.
    pub fn send(
        &self,
        method: &str,
        path: &str,
        token: &str,
        body: &Value,
    ) -> anyhow::Result<(u16, Value)> {
        let url = format!("{}{path}", self.api);
        let req = match method {
            "PUT" => self.agent.put(url),
            "DELETE" => {
                let req = self
                    .agent
                    .delete(url)
                    .header("Bitwarden-Client-Name", CLIENT_ID)
                    .header("Bitwarden-Client-Version", CLIENT_VERSION)
                    .header("Device-Type", DEVICE_TYPE)
                    .header("Authorization", format!("Bearer {token}"));
                return Self::reply(req.call());
            }
            _ => self.agent.post(url),
        };
        let req = req
            .header("Bitwarden-Client-Name", CLIENT_ID)
            .header("Bitwarden-Client-Version", CLIENT_VERSION)
            .header("Device-Type", DEVICE_TYPE);
        let req = if token.is_empty() {
            req
        } else {
            req.header("Authorization", format!("Bearer {token}"))
        };
        Self::reply(req.send_json(body))
    }
}

/// A JSON field by name, any case (Bitwarden and Vaultwarden differ).
pub fn field<'a>(v: &'a Value, k: &str) -> &'a Value {
    v.as_object()
        .and_then(|o| {
            o.get(k).or_else(|| {
                o.iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(k))
                    .map(|x| x.1)
            })
        })
        .unwrap_or(&Value::Null)
}

pub fn str_field(v: &Value, k: &str) -> Option<String> {
    field(v, k).as_str().map(str::to_string)
}

/// The server's short error text (never a body dump).
pub fn error_text(status: u16, v: &Value) -> String {
    let msg = ["error_description", "message", "error"]
        .iter()
        .find_map(|k| str_field(v, k).filter(|s| !s.is_empty()))
        .or_else(|| str_field(field(v, "ErrorModel"), "Message"))
        .unwrap_or_default();
    let msg: String = msg.chars().take(160).collect();
    if msg.is_empty() {
        format!("server said {status}")
    } else {
        format!("{msg} ({status})")
    }
}

pub fn ok(status: u16, v: &Value, what: &str) -> anyhow::Result<()> {
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(anyhow!("{what}: {}", error_text(status, v)))
    }
}

/// An `ok` reply's JSON or the error.
pub fn json(r: anyhow::Result<(u16, Value)>, what: &str) -> anyhow::Result<Value> {
    let (s, v) = r.with_context(|| what.to_string())?;
    ok(s, &v, what)?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers() {
        assert!(check_server("https://vault.example.org/").is_ok());
        assert!(check_server("http://127.0.0.1:8222").is_ok());
        assert!(check_server("http://vault.example.org").is_err());
        assert!(check_server("ftp://x").is_err());
        assert!(check_server("vault.example.org").is_err());
        assert_eq!(server_host("https://v.example.org:8443/x"), "v.example.org");
        let a = Api::new("https://vault.bitwarden.com").unwrap();
        assert_eq!(a.identity, "https://identity.bitwarden.com");
        let a = Api::new("https://v.example.org/").unwrap();
        assert_eq!(
            (a.identity.as_str(), a.api.as_str()),
            (
                "https://v.example.org/identity",
                "https://v.example.org/api"
            )
        );
    }

    #[test]
    fn fields_any_case_and_errors() {
        let v: Value = serde_json::json!({"Key": "k", "error_description": "Two factor required."});
        assert_eq!(str_field(&v, "key").as_deref(), Some("k"));
        assert_eq!(error_text(400, &v), "Two factor required. (400)");
        assert_eq!(error_text(500, &Value::Null), "server said 500");
    }
}
