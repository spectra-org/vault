//! How well one login fits a web page, by each URI's own match rule
//! (Bitwarden's `login.uris[].match`; none: `[autofill] match`, Spectra's
//! default `host`). Tiers, best first: an address rule (starts with,
//! exact, regex) that holds; the same host and port (path under the URI's);
//! the same host and port, another path; the same host, another port; the
//! site's own login (a host or domain rule on the bare site or a sign-in
//! host like `auth.`/`sso.`: a single sign-on account); the same site under
//! a `domain` rule. A login of the same site that its rule does not match
//! is only "near" (ranked in WL1, counted under the bubble's "Other
//! logins…"). The bubble shows the site's tiers only without a host match.

use spectra_vault_core::config::Match;

use crate::vault::item::{Item, host};

pub const URL: u8 = 7;
pub const HOST: u8 = 6;
pub const HOST_PATH: u8 = 5;
pub const HOST_PORT: u8 = 4;
pub const SITE_LOGIN: u8 = 3;
pub const SITE: u8 = 2;
pub const NEAR: u8 = 1;

/// First labels of a site's sign-in host.
const SIGN_IN: [&str; 9] = [
    "login", "auth", "sso", "id", "idp", "account", "accounts", "signin", "identity",
];

/// The bare site (`example.com`) or its sign-in host (`sso.example.com`).
fn site_login(h: &str) -> bool {
    h == base_domain(h) || h.split('.').next().is_some_and(|l| SIGN_IN.contains(&l))
}

/// The page: its host (lowercase) and, when the app said it, its address
/// without query and fragment.
#[derive(Clone, Copy, Debug)]
pub struct Page<'a> {
    pub host: &'a str,
    pub url: Option<&'a str>,
}

/// Second-level labels that are a suffix under a country TLD (`co.uk`).
const SECOND_LEVEL: [&str; 10] = [
    "co", "com", "net", "org", "gov", "edu", "ac", "or", "ne", "go",
];

/// The site part of a host: the last two labels, three under a country
/// suffix like `co.uk`. No public suffix list: a guess.
pub fn base_domain(h: &str) -> &str {
    let labels: Vec<&str> = h.split('.').collect();
    let n = labels.len();
    let take = if n >= 3 && labels[n - 1].len() == 2 && SECOND_LEVEL.contains(&labels[n - 2]) {
        3
    } else {
        2
    };
    if n <= take {
        return h;
    }
    let skip: usize = labels[..n - take].iter().map(|l| l.len() + 1).sum();
    &h[skip..]
}

/// The port (the scheme's default when none is written) and the path of
/// an address; a URI without a scheme counts as https.
fn port_path(uri: &str) -> (u16, &str) {
    let u = uri.trim();
    let (http, rest) = match u.split_once("://") {
        Some((s, r)) => (s.eq_ignore_ascii_case("http"), r),
        None => (false, u),
    };
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let (auth, path) = rest.find('/').map_or((rest, ""), |i| rest.split_at(i));
    let auth = auth.rsplit_once('@').map_or(auth, |(_, a)| a);
    let port = auth
        .rsplit_once(':')
        .and_then(|(_, p)| p.parse().ok())
        .unwrap_or(if http { 80 } else { 443 });
    (port, path)
}

fn without_query(u: &str) -> &str {
    u.trim().split(['?', '#']).next().unwrap_or("")
}

fn regex_matches(pattern: &str, url: &str) -> bool {
    regex::RegexBuilder::new(pattern)
        .case_insensitive(true)
        .size_limit(1 << 20)
        .build()
        .is_ok_and(|r| r.is_match(url))
}

/// One URI against the page under `rule`.
pub fn uri_score(uri: &str, rule: Match, page: Page) -> u8 {
    if rule == Match::Never {
        return 0;
    }
    let url = page.url.map(|u| u.to_lowercase());
    let held = match (rule, &url) {
        (Match::StartsWith, Some(u)) => {
            let w = without_query(uri).to_lowercase();
            !w.is_empty() && u.starts_with(&w)
        }
        (Match::Exact, Some(u)) => {
            without_query(uri).to_lowercase().trim_end_matches('/') == u.trim_end_matches('/')
        }
        (Match::Regex, Some(u)) => regex_matches(uri.trim(), u),
        _ => false,
    };
    if held {
        return URL;
    }
    let Some(h) = host(uri) else { return 0 };
    let same_site = base_domain(&h) == base_domain(page.host);
    match rule {
        Match::Host | Match::Domain if h == page.host => {
            let (port, path) = port_path(uri);
            let (page_port, page_path) = url.as_deref().map_or((port, ""), |u| {
                let (p, path) = port_path(u);
                (p, if path.is_empty() { "/" } else { path })
            });
            let path = path.trim_end_matches('/').to_lowercase();
            if port != page_port {
                HOST_PORT
            } else if path.is_empty() || page_path.is_empty() || page_path.starts_with(&path) {
                HOST
            } else {
                HOST_PATH
            }
        }
        Match::Host | Match::Domain if same_site && site_login(&h) => SITE_LOGIN,
        Match::Domain if same_site => SITE,
        _ if same_site => NEAR,
        _ => 0,
    }
}

/// The login's best URI against the page.
pub fn page_score(item: &Item, page: Page, default: Match) -> u8 {
    item.uris
        .iter()
        .enumerate()
        .map(|(n, u)| {
            let rule = item
                .rules
                .get(n)
                .copied()
                .flatten()
                .and_then(Match::from_bitwarden)
                .unwrap_or(default);
            uri_score(u, rule, page)
        })
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p<'a>(host: &'a str, url: &'a str) -> Page<'a> {
        Page {
            host,
            url: Some(url),
        }
    }

    #[test]
    fn base_domains() {
        assert_eq!(
            base_domain("login.microsoftonline.com"),
            "microsoftonline.com"
        );
        assert_eq!(base_domain("example.org"), "example.org");
        assert_eq!(base_domain("a.b.example.co.uk"), "example.co.uk");
        assert_eq!(base_domain("www.orf.at"), "orf.at");
        assert_eq!(base_domain("localhost"), "localhost");
    }

    #[test]
    fn host_rule_tiers_and_the_site_only_near() {
        let page = p("auth.example.com", "https://auth.example.com/login");
        let s = |u| uri_score(u, Match::Host, page);
        assert_eq!(s("https://auth.example.com"), HOST);
        assert_eq!(s("auth.example.com/login/x"), HOST_PATH);
        assert_eq!(s("https://auth.example.com/"), HOST);
        assert_eq!(s("https://auth.example.com:8443"), HOST_PORT);
        assert_eq!(
            s("https://git.example.com"),
            NEAR,
            "another host: not a match"
        );
        assert_eq!(s("https://example.org"), 0);
        assert_eq!(s("app://firefox"), 0);
        // Without the address (only the host known): same host is enough.
        let bare = Page {
            host: "auth.example.com",
            url: None,
        };
        assert_eq!(
            uri_score("https://auth.example.com/x", Match::Host, bare),
            HOST
        );
    }

    #[test]
    fn domain_rule_takes_the_site_and_never_nothing() {
        let page = p("auth.example.com", "https://auth.example.com/login");
        assert_eq!(
            uri_score("https://git.example.com", Match::Domain, page),
            SITE
        );
        assert_eq!(
            uri_score("https://auth.example.com", Match::Domain, page),
            HOST
        );
        assert_eq!(uri_score("https://auth.example.com", Match::Never, page), 0);
    }

    #[test]
    fn address_rules() {
        let page = p("vault.example.com", "https://vault.example.com/admin");
        let s = |u, r| uri_score(u, r, page);
        assert_eq!(s("https://vault.example.com/admin", Match::Exact), URL);
        assert_eq!(s("https://vault.example.com/admin/", Match::Exact), URL);
        assert_eq!(s("https://vault.example.com/admin?x=1", Match::Exact), URL);
        assert_eq!(s("https://vault.example.com/", Match::Exact), NEAR);
        assert_eq!(s("https://vault.example.com/ad", Match::StartsWith), URL);
        assert_eq!(s("https://vault.example.com/web", Match::StartsWith), NEAR);
        assert_eq!(s(r"^https://vault\.example\.com/admin", Match::Regex), URL);
        assert_eq!(s(r"^https://vault\.example\.com/web", Match::Regex), 0);
        assert_eq!(s("([", Match::Regex), 0, "a broken pattern matches nothing");
        // No address known: address rules can't hold.
        let bare = Page {
            host: "vault.example.com",
            url: None,
        };
        assert_eq!(
            uri_score("https://vault.example.com/admin", Match::Exact, bare),
            NEAR
        );
    }

    #[test]
    fn each_uri_keeps_its_own_rule() {
        let item = Item {
            uris: vec![
                "https://vault.example.com/admin".into(),
                "https://example.com".into(),
            ],
            rules: vec![Some(3), None],
            ..Default::default()
        };
        let page = p("vault.example.com", "https://vault.example.com/");
        assert_eq!(page_score(&item, page, Match::Host), SITE_LOGIN);
        assert_eq!(page_score(&item, page, Match::Domain), SITE_LOGIN);
        let admin = p("vault.example.com", "https://vault.example.com/admin");
        assert_eq!(page_score(&item, admin, Match::Host), URL);
        let never = Item {
            uris: vec!["https://vault.example.com".into()],
            rules: vec![Some(5)],
            ..Default::default()
        };
        assert_eq!(page_score(&never, page, Match::Domain), 0);
    }
}
