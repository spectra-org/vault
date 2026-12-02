//! Accounts per app (114) through the bubble: a rule keeps an account's
//! logins and its "Unlock <name>…" row out of an app; fills are counted;
//! the one-time "Only <account> here?" applies or goes (in the bubble, or
//! on the account page by default).

use std::time::Duration;

use spectra_vault_core::protocol::ClientMsg;
use spectra_vault_core::sheet::Sheet;

use super::atspi::wire::ROLE_PASSWORD_TEXT;
use super::bubble_tests::{focus, focus_on};
use super::field::Focused;
use super::follow_tests::{answer, shown};
use super::tests::{ITEMS, rig_with};

const WORK: &str = r#"[
 {"id":"9","name":"Work SSO","username":"bob@work","password":"pw-work","uris":["https://login.example.org"]}
]"#;
const HOST: Option<&str> = Some("login.example.org");

fn ids(s: &Sheet) -> Vec<String> {
    let Sheet::Autofill { choices, .. } = s else {
        panic!("{s:?}")
    };
    choices.iter().map(|r| r.id.clone()).collect()
}

fn suggest(s: &Sheet) -> &str {
    let Sheet::Autofill { suggest, .. } = s else {
        panic!()
    };
    suggest
}

#[spectra_rt::test]
async fn a_rule_keeps_an_account_out_of_an_app() {
    let r = rig_with(
        "",
        "zen",
        Focused::default(),
        &[("personal", ITEMS, true), ("work", WORK, true)],
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus(ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (_, s) = shown(&mut rx, 2000).await.unwrap();
    assert_eq!(ids(&s), ["personal:1", "work:9"]);
    // Work: only in zen-work.
    r.core.set_scope("work", "", false).unwrap();
    r.core.set_scope("work", "zen-work", true).unwrap();
    r.core.autofill_hide();
    r.core
        .autofill_event(focus_on(10, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (_, s) = shown(&mut rx, 2000).await.unwrap();
    assert_eq!(ids(&s), ["personal:1"]);
    // Locked, it brings no "Unlock work…" row here either.
    r.core.lock(Some("work"), "test");
    r.core.autofill_hide();
    r.core
        .autofill_event(focus_on(11, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (_, s) = shown(&mut rx, 2000).await.unwrap();
    let Sheet::Autofill { unlock, .. } = &s else {
        panic!()
    };
    assert!(unlock.is_empty(), "{unlock:?}");
    let apps = &r.core.state.borrow().accounts[1].apps;
    assert!(!apps.others);
    assert_eq!(apps.apps[0].class, "zen-work");
    assert!(r.core.set_scope("nobody", "zen", true).is_err());
}

#[spectra_rt::test]
async fn fills_are_counted_and_the_suggestion_comes_once() {
    let r = rig_with(
        "[autofill]\nsuggest_after = 2\nsuggest = \"bubble\"\n",
        "zen",
        Focused::default(),
        &[("personal", ITEMS, true), ("work", WORK, true)],
    )
    .await;
    let mut rx = r.core.sheets.subscribe();
    // Two fills from personal in zen, through the bubble.
    for n in 0..2 {
        r.core
            .autofill_event(focus_on(20 + n, ROLE_PASSWORD_TEXT, true, HOST))
            .await;
        let (id, s) = shown(&mut rx, 2000).await.unwrap();
        assert_eq!(suggest(&s), "", "not yet");
        answer(&r.core, id, "personal:1|fill");
        for _ in 0..200 {
            if r.keys.0.lock().unwrap().len() > n as usize {
                break;
            }
            spectra_rt::time::sleep(Duration::from_millis(10)).await;
        }
        spectra_rt::time::sleep(Duration::from_millis(1100)).await;
    }
    let fills = r.core.state.borrow().accounts[0].apps.apps[0].fills;
    assert_eq!(fills, 2);
    r.core
        .autofill_event(focus_on(30, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, s) = shown(&mut rx, 2000).await.unwrap();
    assert_eq!(suggest(&s), "personal");
    assert_eq!(ids(&s), ["personal:1", "work:9"]);
    answer(&r.core, id, "suggest:yes");
    let (id2, s) = shown(&mut rx, 2000).await.unwrap();
    assert_eq!(id2, id, "the same bubble");
    assert_eq!(suggest(&s), "");
    assert_eq!(ids(&s), ["personal:1"], "work is off in zen now");
    let Sheet::Autofill { keyboard, .. } = s else {
        panic!()
    };
    assert!(!keyboard, "the answer takes no keyboard");
    let st = r.core.state.borrow().clone();
    assert!(st.accounts[0].apps.apps[0].on && !st.accounts[1].apps.apps[0].on);
}

#[spectra_rt::test]
async fn not_here_or_ignored_never_asks_again() {
    let r = rig_with(
        "[autofill]\nsuggest_after = 1\nsuggest = \"bubble\"\n",
        "zen",
        Focused::default(),
        &[("personal", ITEMS, true), ("work", WORK, true)],
    )
    .await;
    r.core.fill_recorded("zen", "personal:1");
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(40, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (id, s) = shown(&mut rx, 2000).await.unwrap();
    assert_eq!(suggest(&s), "personal");
    answer(&r.core, id, "suggest:no");
    let (_, s) = shown(&mut rx, 2000).await.unwrap();
    assert_eq!(suggest(&s), "");
    assert_eq!(ids(&s), ["personal:1", "work:9"], "nothing changed");
    r.core.autofill_hide();
    r.core
        .autofill_event(focus_on(41, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (_, s) = shown(&mut rx, 2000).await.unwrap();
    assert_eq!(suggest(&s), "", "once per app");
}

#[spectra_rt::test]
async fn by_default_the_account_page_asks_until_answered() {
    let r = rig_with(
        "[autofill]\nsuggest_after = 1\n",
        "zen",
        Focused::default(),
        &[("personal", ITEMS, true), ("work", WORK, true)],
    )
    .await;
    r.core.fill_recorded("zen", "personal:1");
    let asks = |r: &super::tests::Rig| {
        let st = r.core.state.borrow().clone();
        (
            st.accounts[0].apps.suggest.clone(),
            st.accounts[1].apps.suggest.clone(),
        )
    };
    assert_eq!(asks(&r), (vec!["zen".to_string()], vec![]));
    // Never in the bubble then.
    let mut rx = r.core.sheets.subscribe();
    r.core
        .autofill_event(focus_on(50, ROLE_PASSWORD_TEXT, true, HOST))
        .await;
    let (_, s) = shown(&mut rx, 2000).await.unwrap();
    assert_eq!(suggest(&s), "");
    assert_eq!(asks(&r).0, ["zen"], "still asked: shown is not answered");
    // "Use only personal" there.
    r.core
        .scope_msg(ClientMsg::ScopeSuggest {
            account: "personal".into(),
            app: "zen".into(),
            yes: true,
        })
        .unwrap();
    assert_eq!(asks(&r), (vec![], vec![]));
    let st = r.core.state.borrow().clone();
    let on = |i: usize| {
        st.accounts[i]
            .apps
            .apps
            .iter()
            .find(|a| a.class == "zen")
            .unwrap()
            .on
    };
    assert!(on(0) && !on(1));
}
