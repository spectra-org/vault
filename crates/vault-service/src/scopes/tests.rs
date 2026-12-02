use super::*;

fn on(s: &Scopes, account: &str) -> Vec<(String, bool)> {
    s.view(account)
        .apps
        .into_iter()
        .map(|a| (a.class, a.on))
        .collect()
}

#[test]
fn no_rule_is_every_app() {
    let s = Scopes::default();
    assert!(s.allows("work", "zen"));
    assert!(s.allows("work", ""));
    assert!(s.view("work").others);
    assert_eq!(Scopes::parse(None), s);
    assert_eq!(
        Scopes::parse(Some("not json")),
        s,
        "a broken file: no rules"
    );
}

#[test]
fn only_and_except_by_class_case_and_space_ignored() {
    let mut s = Scopes::default();
    s.set_app("personal", "zen-work", false);
    assert_eq!(
        s.accounts["personal"],
        Rule::Except(["zen-work".into()].into())
    );
    assert!(!s.allows("personal", " Zen-Work "));
    assert!(s.allows("personal", "zen"));
    // Work: nowhere but zen-work and Teams.
    s.set_others("work", false);
    s.set_app("work", "zen-work", true);
    s.set_app("work", "teams-for-linux", true);
    assert!(s.allows("work", "zen-work") && s.allows("work", "teams-for-linux"));
    assert!(!s.allows("work", "zen") && !s.allows("work", "kitty"));
    assert!(!s.view("work").others);
    // Back on: except-nothing is no rule.
    s.set_app("personal", "zen-work", true);
    assert!(!s.accounts.contains_key("personal"));
    assert!(
        s.known().contains("zen-work"),
        "an app once added stays listed"
    );
}

#[test]
fn the_others_switch_keeps_what_the_listed_apps_show() {
    let mut s = Scopes::default();
    s.record("zen", "work");
    s.record("kitty", "work");
    s.set_app("work", "kitty", false);
    // Off: only what was on (zen), kitty stays off.
    s.set_others("work", false);
    assert_eq!(s.accounts["work"], Rule::Only(["zen".into()].into()));
    assert_eq!(
        on(&s, "work"),
        [("kitty".into(), false), ("zen".into(), true)]
    );
    // On again: every other app, kitty still off.
    s.set_others("work", true);
    assert_eq!(s.accounts["work"], Rule::Except(["kitty".into()].into()));
    // Turning it on twice changes nothing.
    s.set_others("work", true);
    assert_eq!(s.accounts["work"], Rule::Except(["kitty".into()].into()));
}

#[test]
fn forget_and_remove_account() {
    let mut s = Scopes::default();
    s.record("zen-work", "work");
    s.set_app("personal", "zen-work", false);
    s.mark_asked("zen-work");
    s.forget("ZEN-WORK");
    assert!(s.known().is_empty());
    assert!(s.accounts.is_empty() && s.asked.is_empty());
    s.record("zen", "work");
    s.set_app("work", "zen", false);
    s.remove_account("work");
    assert!(s.accounts.is_empty());
    assert_eq!(s.view("x").apps[0].fills, 0);
}

#[test]
fn view_counts_fills_per_account() {
    let mut s = Scopes::default();
    for _ in 0..3 {
        s.record("zen-work", "work");
    }
    s.record("zen-work", "personal");
    s.record("", "work");
    let v = s.view("work");
    assert_eq!(v.apps.len(), 1, "no empty class");
    assert_eq!((v.apps[0].class.as_str(), v.apps[0].fills), ("zen-work", 3));
    assert_eq!(s.view("personal").apps[0].fills, 1);
}

#[test]
fn round_trip_text() {
    let mut s = Scopes::default();
    s.set_others("work", false);
    s.set_app("work", "zen-work", true);
    s.record("zen-work", "work");
    let t = s.text();
    assert!(t.contains("\"only\""), "{t}");
    assert_eq!(Scopes::parse(Some(&t)), s);
}

const BOTH: &[&str] = &["personal", "work"];

#[test]
fn suggests_once_after_n_fills_from_one_account() {
    let mut s = Scopes::default();
    s.record("zen-work", "work");
    s.record("zen-work", "work");
    assert_eq!(s.suggestion("zen-work", BOTH, 3), None, "not yet");
    s.record("zen-work", "work");
    assert_eq!(s.suggestion("zen-work", BOTH, 3), Some("work".into()));
    assert_eq!(s.suggestion("zen-work", BOTH, 0), None, "switched off");
    assert_eq!(s.suggestion("zen-work", &["work"], 3), None, "one account");
    s.mark_asked("zen-work");
    assert_eq!(s.suggestion("zen-work", BOTH, 3), None, "once");
}

#[test]
fn no_suggestion_when_another_account_filled_there_or_a_rule_decides() {
    let mut s = Scopes::default();
    for _ in 0..5 {
        s.record("zen", "personal");
    }
    s.record("zen", "work");
    assert_eq!(s.suggestion("zen", BOTH, 3), None);
    // A rule already keeps work out of kitty: one account left there.
    for _ in 0..3 {
        s.record("kitty", "personal");
    }
    s.set_app("work", "kitty", false);
    assert_eq!(s.suggestion("kitty", BOTH, 3), None);
}

#[test]
fn use_only_turns_the_others_off_there() {
    let mut s = Scopes::default();
    s.set_others("personal", false);
    s.set_app("personal", "zen", true);
    s.use_only("zen-work", "work", &["personal", "work", "old"]);
    assert!(s.allows("work", "zen-work"));
    assert!(!s.allows("personal", "zen-work") && !s.allows("old", "zen-work"));
    assert!(s.allows("work", "zen"), "work keeps every other app");
    assert!(s.allows("old", "zen"));
    assert!(s.asked.contains("zen-work"));
    // Work had an `only` rule without the class: it gets it.
    let mut s = Scopes::default();
    s.set_others("work", false);
    s.use_only("zen-work", "work", BOTH);
    assert!(s.allows("work", "zen-work"));
}
