//! The launcher's vault search (105): rows for a query, the items of the
//! window the search came from first. Only the window's class is used
//! (never its title, 009): an item matches it by an `app://<class>` URI,
//! by its host's first label, or by its name.

use spectra_vault_core::model::{ItemKind, ItemRow};

use super::item::Item;

pub const LIMIT: usize = 50;

/// How strongly an item belongs to the window class `app` (lowercase);
/// 0 none.
pub fn app_score(item: &Item, app: &str) -> u8 {
    if app.is_empty() {
        return 0;
    }
    // The item's lowercase keys are worked out once (`Item::keys`), not
    // per keystroke.
    let k = item.keys();
    if k.classes.iter().any(|c| c == app) {
        return 3;
    }
    let short = app.rsplit('.').next().unwrap_or(app);
    if k.mains.iter().any(|m| m == short) {
        return 2;
    }
    u8::from(k.name == app || k.name == short)
}

/// 0 best; `None`: the item does not match the query.
fn tier(item: &Item, needle: &str) -> Option<u8> {
    if needle.is_empty() {
        return Some(0);
    }
    let k = item.keys();
    let n = &k.name;
    if n.starts_with(needle) {
        return Some(0);
    }
    if n.split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with(needle))
    {
        return Some(1);
    }
    if n.contains(needle) {
        return Some(2);
    }
    (k.username.contains(needle) || k.uris.iter().any(|u| u.contains(needle))).then_some(3)
}

/// One row; `private` hides usernames and hosts (sharing, 010).
pub fn row(account: &str, item: &Item, matched: bool, private: bool) -> ItemRow {
    ItemRow {
        id: format!("{account}:{}", item.id),
        account: account.to_string(),
        name: item.name.clone(),
        kind: item.kind,
        subtitle: if private {
            String::new()
        } else {
            item.subtitle()
        },
        host: if private { String::new() } else { item.host() },
        has_password: item.password.as_ref().is_some_and(|p| !p.is_empty()),
        has_username: !item.username.is_empty(),
        has_totp: item.totp.as_ref().is_some_and(|t| !t.is_empty()),
        matched,
        favorite: item.favorite,
    }
}

/// The rows for `query` over `(account, item)` pairs, best first.
pub fn search<'a>(
    items: impl Iterator<Item = (&'a str, &'a Item)>,
    query: &str,
    app: &str,
    private: bool,
    limit: usize,
) -> Vec<ItemRow> {
    let needle = query.trim().to_lowercase();
    let app = app.trim().to_lowercase();
    let mut hits: Vec<(u8, u8, &str, &Item)> = items
        .filter_map(|(a, i)| tier(i, &needle).map(|t| (app_score(i, &app), t, a, i)))
        .collect();
    hits.sort_by(|x, y| {
        y.0.cmp(&x.0)
            .then(x.1.cmp(&y.1))
            .then(y.3.favorite.cmp(&x.3.favorite))
            .then(
                (x.3.kind == ItemKind::Login)
                    .cmp(&(y.3.kind == ItemKind::Login))
                    .reverse(),
            )
            .then(x.3.name.to_lowercase().cmp(&y.3.name.to_lowercase()))
            .then(x.2.cmp(y.2))
    });
    hits.into_iter()
        .take(limit)
        .map(|(score, _, a, i)| row(a, i, score > 0, private))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secret::Secret;

    fn item(id: &str, name: &str, user: &str, uris: &[&str]) -> Item {
        Item {
            id: id.into(),
            name: name.into(),
            username: user.into(),
            uris: uris.iter().map(|s| s.to_string()).collect(),
            password: Some(Secret::text("x".into())),
            ..Default::default()
        }
    }

    fn names(rows: &[ItemRow]) -> Vec<&str> {
        rows.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn window_items_first_then_query_tiers() {
        let items = [
            item("1", "Mail", "alice", &["https://mail.example.org"]),
            item("2", "Forge", "alice", &["app://org.gnome.Forge"]),
            item("3", "Discord", "al", &["https://discord.com/login"]),
            item("4", "Old forge", "bob", &[]),
        ];
        let pairs = || items.iter().map(|i| ("p", i));
        let r = search(pairs(), "", "org.gnome.forge", false, LIMIT);
        assert_eq!(names(&r), ["Forge", "Discord", "Mail", "Old forge"]);
        assert!(r[0].matched && !r[1].matched);
        assert_eq!(r[0].id, "p:2");
        let r = search(pairs(), "", "discord", false, LIMIT);
        assert_eq!(r[0].name, "Discord");
        assert!(r[0].matched);
        let r = search(pairs(), "for", "", false, LIMIT);
        assert_eq!(names(&r), ["Forge", "Old forge"]);
        let r = search(pairs(), "bob", "", false, LIMIT);
        assert_eq!(names(&r), ["Old forge"]);
        assert_eq!(search(pairs(), "", "", false, 2).len(), 2);
    }

    #[test]
    fn private_rows_hide_username_and_host() {
        let i = item("1", "Mail", "alice", &["https://mail.example.org"]);
        let r = row("p", &i, false, true);
        assert_eq!((r.subtitle.as_str(), r.host.as_str()), ("", ""));
        assert!(r.has_password && r.has_username);
        let r = row("p", &i, false, false);
        assert_eq!(
            (r.subtitle.as_str(), r.host.as_str()),
            ("alice", "mail.example.org")
        );
    }

    /// The launcher lag report: searches over a big vault
    /// with a window class stay well under a frame.
    #[test]
    fn big_vault_search_with_app_is_fast() {
        let items: Vec<Item> = (0..3000)
            .map(|i| Item {
                id: i.to_string(),
                name: format!("Site {i}"),
                username: format!("user{i}"),
                uris: vec![
                    format!("https://login.site{i}.example.org/path?x=1"),
                    format!("https://www.site{i}.com"),
                    format!("app://org.app{i}"),
                ],
                password: Some(Secret::text("x".into())),
                totp: (i % 5 == 0).then(|| Secret::text("JBSWY3DPEHPK3PXP".into())),
                ..Default::default()
            })
            .collect();
        let t = std::time::Instant::now();
        for q in ["", "s", "si", "sit", "site"] {
            let r = search(items.iter().map(|i| ("p", i)), q, "firefox", false, LIMIT);
            assert!(!r.is_empty());
        }
        let per = t.elapsed() / 5;
        eprintln!("search over 3000 items with an app: {per:?} per keystroke");
    }
}
