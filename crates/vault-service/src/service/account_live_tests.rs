//! The accounts page's sign-in against a throwaway Vaultwarden (106):
//! `account_add` with authenticator 2FA through the flow's steps (a wrong
//! code asked again, then the right one), the account kept (fields in the
//! kit's accounts.json, keys in its keys.json), unlocked and synced; sign
//! out; sign in again. Runs when `SPECTRA_TEST_VAULTWARDEN` is set.

use serde_json::Value;

use super::live_tests::start;
use crate::bitwarden::testkit::{self, Vaultwarden};
use crate::totp;

fn step_of(l: &str) -> Value {
    serde_json::from_str::<Value>(l).unwrap()["vault"]["signin"].clone()
}

#[spectra_rt::test]
async fn add_with_authenticator_code_sign_out_and_in() {
    let Some(vw) = Vaultwarden::start() else {
        eprintln!("SPECTRA_TEST_VAULTWARDEN not set: skipped");
        return;
    };
    let s = vw.url.clone();
    testkit::register(&s, "dana@test.local", "correct horse dana").unwrap();
    let w = testkit::writer(&s, "dana@test.local", "correct horse dana").unwrap();
    w.note("Diary", "dear diary").unwrap();
    let seed = w.enable_totp().unwrap();

    let t = tempfile::tempdir().unwrap();
    let state = t.path().join("state");
    let mut r = start(t.path(), &state).await;
    r.send(&format!(
        r#"{{"type":"account_add","req":"1","form":{{"name":"dana","server":"{s}","email":"Dana@Test.local","password":"correct horse dana"}}}}"#
    ))
    .await;
    let l = r.until("vault_done").await;
    assert!(l.contains("\"ok\":true"), "{l}");
    let l = r.until("\"step\":\"code\"").await;
    assert_eq!(step_of(&l)["code_kind"], "totp");
    // A wrong code: Vaultwarden refuses, the step comes again.
    r.send(r#"{"type":"account_answer","code":"000000"}"#).await;
    let l = r.until("wrong code, try again").await;
    assert_eq!(step_of(&l)["step"], "code");
    // The current step was spent enabling it: the next one.
    let used = (totp::now() + 30) / 30;
    let code = totp::code(&totp::parse(&seed).unwrap(), totp::now() + 30).code;
    r.send(&format!(r#"{{"type":"account_answer","code":"{code}"}}"#))
        .await;
    let l = r.until("\"step\":\"done\"").await;
    assert_eq!(step_of(&l)["server"], "127.0.0.1");
    let l = r.until("\"items\":1").await;
    assert!(
        l.contains("\"status\":\"unlocked\"") && l.contains("\"login\":\"ok\""),
        "{l}"
    );
    assert!(!l.contains("correct horse"));

    let dir = state.clone();
    let fields = std::fs::read_to_string(dir.join("accounts.json")).unwrap();
    assert!(
        fields.contains("\"email\": \"dana@test.local\""),
        "{fields}"
    );
    assert!(!fields.contains("user_key"), "{fields}");
    let keys = std::fs::read_to_string(dir.join("dana/keys.json")).unwrap();
    assert!(keys.contains("user_key") && !keys.contains("correct horse"));

    // Sign out: listed, sign in needed; then in again (code asked again).
    r.send(r#"{"type":"account_logout","req":"2","account":"dana"}"#)
        .await;
    r.until("\"login\":\"needed\"").await;
    assert!(!dir.join("dana/keys.json").exists());
    r.send(r#"{"type":"account_login","req":"3","account":"dana","form":{"password":"correct horse dana"}}"#)
        .await;
    r.until("\"step\":\"code\"").await;
    // Vaultwarden takes no step twice: wait for the next one.
    while totp::now() / 30 < used {
        spectra_rt::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    let code = totp::code(&totp::parse(&seed).unwrap(), totp::now() + 30).code;
    r.send(&format!(r#"{{"type":"account_answer","code":"{code}"}}"#))
        .await;
    r.until("\"step\":\"done\"").await;
    r.until("\"items\":1").await;
    r.quit().await;
}
