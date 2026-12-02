//! Test connection for a Bitwarden or Vaultwarden server (106, the kit's
//! `ConnectionTest`): `GET <api>/config`, anonymous. It tells what answers
//! (Vaultwarden says its name) without the master password, so the result
//! is always `unchecked` for the sign-in itself.

use std::time::{Duration, Instant};

use serde_json::Value;
use spectra_accounts::check::{ConnectionTest, Outcome, Problem};
use spectra_accounts::flow::Form;
use spectra_rt::BoxFuture;
use spectra_vault_core::config::accounts::server_url;

use super::http::{field, server_host, str_field};

pub struct BitwardenTest;

/// The API's `/config` address for a server.
pub fn config_url(server: &str) -> String {
    match server_host(server).as_str() {
        "bitwarden.com" | "vault.bitwarden.com" => "https://api.bitwarden.com/config".into(),
        "bitwarden.eu" | "vault.bitwarden.eu" => "https://api.bitwarden.eu/config".into(),
        _ => format!("{}/api/config", server.trim_end_matches('/')),
    }
}

/// A reply as an outcome (the latency is the caller's).
pub fn judge(status: u16, body: &Value) -> Outcome {
    match status {
        200..=299 => {}
        401 | 403 => return Outcome::failed(Problem::LoginPage),
        404 => return Outcome::failed(Problem::NotFound),
        _ => return Outcome::failed(Problem::Server),
    }
    let Some(version) = str_field(body, "version") else {
        return Outcome::failed(if body.is_string() {
            Problem::LoginPage
        } else {
            Problem::WrongKind
        });
    };
    let name = str_field(field(body, "server"), "name").unwrap_or_else(|| "Bitwarden".into());
    Outcome {
        ok: true,
        warn: Some("unchecked".into()),
        server: Some(format!("{name} (API {version})")),
        ..Default::default()
    }
}

fn problem(e: &ureq::Error) -> Problem {
    match e {
        ureq::Error::Timeout(_) => Problem::Timeout,
        ureq::Error::HostNotFound => Problem::Dns,
        ureq::Error::ConnectionFailed => Problem::Connection,
        ureq::Error::Io(_) => Problem::Connection,
        e if format!("{e}").to_lowercase().contains("certificate") => Problem::Tls,
        e if format!("{e}").to_lowercase().contains("tls") => Problem::Tls,
        _ => Problem::Network,
    }
}

fn probe(server: &str) -> Outcome {
    let agent = ureq::Agent::from(
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .user_agent("Spectra vault")
            .build(),
    );
    let t0 = Instant::now();
    let r = agent.get(config_url(server)).call();
    let ms = t0.elapsed().as_millis() as u64;
    let mut o = match r {
        Err(e) => Outcome::failed(problem(&e)),
        Ok(mut resp) => {
            let status = resp.status().as_u16();
            let text = resp.body_mut().read_to_string().unwrap_or_default();
            let v = serde_json::from_str(&text).unwrap_or(Value::String(String::new()));
            judge(status, &v)
        }
    };
    o.latency_ms = Some(ms);
    o
}

impl ConnectionTest for BitwardenTest {
    fn test<'a>(&'a self, form: &'a Form) -> BoxFuture<'a, Outcome> {
        let url = form.field("url").unwrap_or_default().to_string();
        Box::pin(async move {
            let Ok(server) = server_url(&url) else {
                return Outcome::failed(Problem::BadUrl);
            };
            spectra_rt::spawn_blocking(move || probe(&server))
                .await
                .unwrap_or_else(|_| Outcome::failed(Problem::Network))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn addresses_and_replies() {
        assert_eq!(
            config_url("https://vault.bitwarden.eu"),
            "https://api.bitwarden.eu/config"
        );
        assert_eq!(
            config_url("http://127.0.0.1:8222/"),
            "http://127.0.0.1:8222/api/config"
        );
        let o = judge(
            200,
            &json!({"version":"2025.12.0","server":{"name":"Vaultwarden","url":"x"}}),
        );
        assert!(o.ok);
        assert_eq!(o.server.as_deref(), Some("Vaultwarden (API 2025.12.0)"));
        assert_eq!(o.warn.as_deref(), Some("unchecked"));
        let o = judge(200, &json!({"version":"2026.1.0","server":null}));
        assert_eq!(o.server.as_deref(), Some("Bitwarden (API 2026.1.0)"));
        assert_eq!(judge(404, &Value::Null).problem, Some(Problem::NotFound));
        assert_eq!(
            judge(200, &json!({"x":1})).problem,
            Some(Problem::WrongKind)
        );
        assert_eq!(
            judge(200, &Value::String(String::new())).problem,
            Some(Problem::LoginPage)
        );
    }
}
