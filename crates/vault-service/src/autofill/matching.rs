//! Which logins a Fill offers. With a page (a browser that said its
//! address): each login by its URIs' own match rules (`rules`). Without
//! one: the launcher's window match (`search::app_score`: `app://<class>`,
//! the host's main label, the name).
//! WL1 (`candidates`): the matches, then the same site's other logins;
//! nothing at all: every login, favourites first, so the sheet is never a
//! dead end (inferred).
//! The bubble (`bubble`): the logins for this host; without one, the
//! site's own login (the bare site or its sign-in host: single sign-on)
//! and `domain`-rule matches; at most `BUBBLE_ROWS`, the rest (and the
//! site's other logins) counted under "Other logins…".

use spectra_vault_core::config::Match;
use spectra_vault_core::model::{ItemKind, ItemRow};

use super::rules::{HOST_PORT, Page, SITE, page_score};
use crate::scopes::Scopes;
use crate::vault::item::Item;
use crate::vault::search::{app_score, row};

pub const LIMIT: usize = 20;
pub const BUBBLE_ROWS: usize = 5;

/// The window and page a fill is for.
#[derive(Clone, Copy, Debug)]
pub struct Target<'a> {
    pub class: &'a str,
    pub page: Option<Page<'a>>,
    /// `[autofill] match`: the rule of URIs without their own.
    pub default: Match,
}

/// The open accounts whose logins a fill may offer for this window class
/// and page host: the one place that scopes accounts (114: by the class
/// only; the host is for later).
pub fn accounts<'n>(
    scopes: &Scopes,
    class: &str,
    _host: Option<&str>,
    open: Vec<&'n str>,
) -> Vec<&'n str> {
    open.into_iter()
        .filter(|a| scopes.allows(a, class))
        .collect()
}

fn fillable(item: &Item) -> bool {
    item.kind == ItemKind::Login
        && (!item.username.is_empty() || item.password.as_ref().is_some_and(|p| !p.is_empty()))
}

/// Every fillable login with its score, best first. A page's score is a
/// `rules` tier (a match from `SITE` up); a class's is `app_score` scaled
/// to count as a match.
fn ranked<'a>(
    items: impl Iterator<Item = (&'a str, &'a Item)>,
    t: Target,
) -> Vec<(u8, &'a str, &'a Item)> {
    let class = t.class.trim().to_lowercase();
    let host = t.page.map(|p| p.host.trim().to_lowercase());
    let url = t.page.and_then(|p| p.url);
    let page = host
        .as_deref()
        .filter(|h| !h.is_empty())
        .map(|host| Page { host, url });
    let mut hits: Vec<(u8, &str, &Item)> = items
        .filter(|(_, i)| fillable(i))
        .map(|(a, i)| {
            let s = match page {
                Some(p) => page_score(i, p, t.default),
                None => match app_score(i, &class) {
                    0 => 0,
                    n => SITE + n,
                },
            };
            (s, a, i)
        })
        .collect();
    hits.sort_by(|x, y| {
        y.0.cmp(&x.0)
            .then(y.2.favorite.cmp(&x.2.favorite))
            .then(x.2.name.to_lowercase().cmp(&y.2.name.to_lowercase()))
            .then(x.1.cmp(y.1))
    });
    hits
}

/// WL1's rows, best first.
pub fn candidates<'a>(
    items: impl Iterator<Item = (&'a str, &'a Item)>,
    t: Target,
    private: bool,
    limit: usize,
) -> Vec<ItemRow> {
    let all = ranked(items, t);
    let any = all.iter().any(|(s, _, _)| *s > 0);
    all.into_iter()
        .filter(|(s, _, _)| !any || *s > 0)
        .take(limit)
        .map(|(s, a, i)| row(a, i, s >= SITE, private))
        .collect()
}

/// The bubble's rows and how many more matches there are.
pub fn bubble<'a>(
    items: impl Iterator<Item = (&'a str, &'a Item)>,
    t: Target,
    private: bool,
) -> (Vec<ItemRow>, usize) {
    let all = ranked(items, t);
    let host_match = t.page.is_some() && all.first().is_some_and(|(s, _, _)| *s >= HOST_PORT);
    let floor = if host_match { HOST_PORT } else { SITE };
    let paged = t.page.is_some_and(|p| !p.host.trim().is_empty());
    let hits: Vec<_> = all
        .iter()
        .filter(|(s, _, _)| *s >= floor)
        .cloned()
        .collect();
    // Without a host match the site's other logins wait under "Other
    // logins…"; in a browser that never tells the page (qutebrowser without
    // its bridge) with nothing for its class, every login does.
    let near = if host_match {
        0
    } else if !paged && hits.is_empty() && super::page::tells_no_page(t.class) {
        all.len()
    } else {
        all.iter().filter(|(s, _, _)| *s > 0 && *s < SITE).count()
    };
    let more = hits.len().saturating_sub(BUBBLE_ROWS) + near;
    let rows = hits
        .into_iter()
        .take(BUBBLE_ROWS)
        .map(|(_, a, i)| row(a, i, true, private))
        .collect();
    (rows, more)
}

/// The fill key's direct fill: the one login the bubble would show first
/// when no other ranks the same (None: no match, or a tie).
pub fn best<'a>(items: impl Iterator<Item = (&'a str, &'a Item)>, t: Target) -> Option<ItemRow> {
    let all = ranked(items, t);
    let host_match = t.page.is_some() && all.first().is_some_and(|(s, _, _)| *s >= HOST_PORT);
    let floor = if host_match { HOST_PORT } else { SITE };
    let mut hits = all.into_iter().filter(|(s, _, _)| *s >= floor);
    let (s, a, i) = hits.next()?;
    if hits.next().is_some_and(|(s2, _, _)| s2 == s) {
        return None;
    }
    Some(row(a, i, true, false))
}

/// The bubble opened under "Other logins…": every match, the site's other
/// logins too, uncapped.
pub fn expanded<'a>(
    items: impl Iterator<Item = (&'a str, &'a Item)>,
    t: Target,
    private: bool,
) -> Vec<ItemRow> {
    ranked(items, t)
        .into_iter()
        .filter(|(s, _, _)| *s > 0)
        .map(|(s, a, i)| row(a, i, s >= SITE, private))
        .collect()
}

/// Every fillable login (the expanded bubble's search), by name.
pub fn everything<'a>(
    items: impl Iterator<Item = (&'a str, &'a Item)>,
    private: bool,
) -> Vec<ItemRow> {
    let mut all: Vec<_> = items.filter(|(_, i)| fillable(i)).collect();
    all.sort_by(|x, y| {
        y.1.favorite
            .cmp(&x.1.favorite)
            .then(x.1.name.to_lowercase().cmp(&y.1.name.to_lowercase()))
            .then(x.0.cmp(y.0))
    });
    all.into_iter()
        .map(|(a, i)| row(a, i, false, private))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::Secret;

    fn login(id: &str, name: &str, uris: &[&str]) -> Item {
        Item {
            id: id.into(),
            name: name.into(),
            username: format!("{name}-user"),
            uris: uris.iter().map(|s| s.to_string()).collect(),
            password: Some(Secret::text("x".into())),
            ..Default::default()
        }
    }

    fn names(r: &[ItemRow]) -> Vec<&str> {
        r.iter().map(|r| r.name.as_str()).collect()
    }

    fn web<'a>(host: &'a str, url: &'a str, default: Match) -> Target<'a> {
        Target {
            class: "zen",
            page: Some(Page {
                host,
                url: Some(url),
            }),
            default,
        }
    }

    fn app(class: &str) -> Target<'_> {
        Target {
            class,
            page: None,
            default: Match::Host,
        }
    }

    /// A real list: many `*.example.com` logins, no rule
    /// of their own; one for `vault.example.com/admin`.
    fn site(with_auth: bool) -> Vec<Item> {
        let mut v: Vec<Item> = [
            "actual",
            "cloud",
            "firefly",
            "git",
            "immich",
            "jellyfin",
            "ldap",
            "music",
            "ntfy",
            "obsidian",
            "tandoor",
            "paperless",
            "grafana",
            "home",
            "mealie",
            "dav",
        ]
        .iter()
        .enumerate()
        .map(|(n, s)| login(&n.to_string(), s, &[&format!("https://{s}.example.com")]))
        .collect();
        v.push(login(
            "va",
            "vault admin",
            &["https://vault.example.com/admin"],
        ));
        if with_auth {
            v.push(login("au", "authelia", &["https://auth.example.com"]));
            v.push(login(
                "au2",
                "authelia (old)",
                &["https://auth.example.com:9091"],
            ));
        }
        v
    }

    #[test]
    fn a_subdomain_page_gets_only_its_host_under_the_host_default() {
        let items = site(true);
        let it = || items.iter().map(|i| ("p", i));
        let t = web(
            "auth.example.com",
            "https://auth.example.com/login",
            Match::Host,
        );
        let (rows, more) = bubble(it(), t, false);
        assert_eq!(names(&rows), ["authelia", "authelia (old)"], "port last");
        assert_eq!(more, 0);
        // No login for this host: no bubble at all.
        let items = site(false);
        let (rows, _) = bubble(items.iter().map(|i| ("p", i)), t, false);
        assert!(rows.is_empty());
        // WL1 ("Other logins…") still ranks the site's logins, unmatched.
        let r = candidates(items.iter().map(|i| ("p", i)), t, false, LIMIT);
        assert_eq!(r.len(), 17);
        assert!(r.iter().all(|r| !r.matched));
    }

    #[test]
    fn the_sites_own_login_comes_first_on_its_sign_in_page() {
        // The user's SSO account: "example.com / alice" on the bare site.
        let mut items = site(false);
        items.push(login(
            "sso",
            "example.com / alice",
            &["https://example.com"],
        ));
        let t = web(
            "auth.example.com",
            "https://auth.example.com/login",
            Match::Host,
        );
        let (rows, more) = bubble(items.iter().map(|i| ("p", i)), t, false);
        assert_eq!(names(&rows), ["example.com / alice"]);
        assert_eq!(more, 17, "the other subdomains under Other logins…");
        // A sign-in host counts the same (sso.), next to the bare site.
        items.push(login("s2", "keycloak", &["https://sso.example.com"]));
        let (rows, _) = bubble(items.iter().map(|i| ("p", i)), t, false);
        assert_eq!(names(&rows), ["example.com / alice", "keycloak"]);
        // WL1: those first, matched; the rest after them.
        let r = candidates(items.iter().map(|i| ("p", i)), t, false, LIMIT);
        assert_eq!(names(&r[..2]), ["example.com / alice", "keycloak"]);
        assert!(r[0].matched && !r[2].matched);
        // A login for the page's host itself wins: the site's drop out.
        items.push(login("au", "authelia", &["https://auth.example.com"]));
        let (rows, more) = bubble(items.iter().map(|i| ("p", i)), t, false);
        assert_eq!((names(&rows), more), (vec!["authelia"], 0));
    }

    #[test]
    fn domain_default_shows_the_site_only_without_a_host_match_and_five_at_most() {
        let items = site(false);
        let t = web(
            "auth.example.com",
            "https://auth.example.com/login",
            Match::Domain,
        );
        let (rows, more) = bubble(items.iter().map(|i| ("p", i)), t, false);
        assert_eq!(rows.len(), BUBBLE_ROWS);
        assert_eq!(more, 17 - BUBBLE_ROWS);
        let items = site(true);
        let (rows, more) = bubble(items.iter().map(|i| ("p", i)), t, false);
        assert_eq!(names(&rows), ["authelia", "authelia (old)"]);
        assert_eq!(more, 0, "the site's logins drop out next to a host match");
    }

    #[test]
    fn rules_from_bitwarden_win_over_the_default() {
        let mut items = site(false);
        // git: `domain` on the item itself.
        items[3].rules = vec![Some(0)];
        // vault admin: `exact`.
        items[16].rules = vec![Some(3)];
        let it = || items.iter().map(|i| ("p", i));
        let t = web(
            "auth.example.com",
            "https://auth.example.com/login",
            Match::Host,
        );
        assert_eq!(names(&bubble(it(), t, false).0), ["git"]);
        let t = web(
            "vault.example.com",
            "https://vault.example.com/admin",
            Match::Host,
        );
        assert_eq!(names(&bubble(it(), t, false).0), ["vault admin"]);
        let t = web(
            "vault.example.com",
            "https://vault.example.com/",
            Match::Host,
        );
        assert_eq!(
            names(&bubble(it(), t, false).0),
            ["git"],
            "exact fails on /"
        );
    }

    #[test]
    fn page_host_ranks_exact_then_other_paths_and_ignores_the_class() {
        let items = [
            login("1", "Example", &["https://example.org"]),
            login("2", "Example login", &["https://login.example.org/x"]),
            login("5", "Example root", &["https://login.example.org"]),
            login("3", "Firefox sync", &["app://firefox"]),
            login("4", "Other", &["https://other.net"]),
        ];
        let it = || items.iter().map(|i| ("p", i));
        let t = web(
            "login.example.org",
            "https://login.example.org/y",
            Match::Host,
        );
        let r = candidates(it(), t, false, LIMIT);
        assert_eq!(names(&r), ["Example root", "Example login", "Example"]);
        assert_eq!(
            r.iter().map(|r| r.matched).collect::<Vec<_>>(),
            [true, true, true],
            "the bare site counts as the site's own login"
        );
    }

    #[test]
    fn class_without_host_and_fallback_to_all_logins() {
        let mut fav = login("9", "Zed", &[]);
        fav.favorite = true;
        let note = Item {
            id: "n".into(),
            name: "Forge note".into(),
            kind: ItemKind::Note,
            ..Default::default()
        };
        let items = [
            login("1", "Forge", &["app://org.gnome.Forge"]),
            login("2", "Mail", &["https://mail.example.org"]),
            fav,
            note,
        ];
        let it = || items.iter().map(|i| ("p", i));
        let r = candidates(it(), app("org.gnome.Forge"), false, LIMIT);
        assert_eq!(names(&r), ["Forge"]);
        assert_eq!(
            names(&bubble(it(), app("org.gnome.Forge"), false).0),
            ["Forge"]
        );
        // Nothing for this app: every login (not the note), favourites first.
        let r = candidates(it(), app("kitty"), false, LIMIT);
        assert_eq!(names(&r), ["Zed", "Forge", "Mail"]);
        assert!(r.iter().all(|r| !r.matched));
        assert!(bubble(it(), app("kitty"), false).0.is_empty());
        // No login for the page either: the same fallback.
        let t = web("nowhere.test", "https://nowhere.test/", Match::Host);
        let r = candidates(it(), t, false, 2);
        assert_eq!(names(&r), ["Zed", "Forge"]);
    }

    #[test]
    fn accounts_by_the_window_class() {
        let open = || vec!["personal", "work"];
        let mut s = Scopes::default();
        assert_eq!(accounts(&s, "zen", None, open()), ["personal", "work"]);
        s.set_app("personal", "zen-work", false);
        s.set_others("work", false);
        s.set_app("work", "zen-work", true);
        assert_eq!(accounts(&s, "Zen-Work", None, open()), ["work"]);
        assert_eq!(accounts(&s, "zen", Some("x.org"), open()), ["personal"]);
        assert!(accounts(&s, "zen-work", None, vec!["personal"]).is_empty());
    }

    #[test]
    fn private_rows_hide_usernames() {
        let items = [login("1", "Forge", &["app://forge"])];
        let r = candidates(items.iter().map(|i| ("p", i)), app("forge"), true, LIMIT);
        assert_eq!((r[0].subtitle.as_str(), r[0].host.as_str()), ("", ""));
    }
}
