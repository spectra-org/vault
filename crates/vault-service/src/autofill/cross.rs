//! A login filled on a page it is not for: only the user's own pick from
//! "Other logins…" gets that far, and it fills after the bubble asked
//! ("Fill the ldap.example.com login on auth.example.com?"), never by
//! itself. "Remember" adds the page's origin to the login's URIs (written
//! to the account like any edit, so to the Bitwarden server too).

use std::sync::Arc;

use spectra_vault_core::library::{ItemEdit, Link};

use super::bubble::Target;
use super::page::bare_origin;
use super::rules::{Page, SITE, page_score};
use super::sheet::View;
use crate::service::Core;
use crate::vault::item::Item;

/// Whether `item` may fill into `page` without the user's yes: its own
/// rules match the page (a near login of the same site does not).
pub fn for_page(item: &Item, page: Page, default: spectra_vault_core::config::Match) -> bool {
    page_score(item, page, default) >= SITE
}

/// The page's `scheme://host[:port]`: the extension's frame origin, else
/// the address AT-SPI or the bridge told.
pub fn page_origin(t: &Target) -> Option<String> {
    if let Some(b) = &t.browser {
        return bare_origin(&b.field.origin);
    }
    let url = t.url.as_deref()?;
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    bare_origin(&format!("{scheme}://{}", &rest[..end]))
}

/// The answer the confirmation gives: (item id, remember).
pub fn parse(choice: &str) -> Option<(&str, bool)> {
    if let Some(id) = choice.strip_prefix("cross_remember:") {
        return Some((id, true));
    }
    choice.strip_prefix("cross:").map(|id| (id, false))
}

impl Core {
    /// The item a bubble pick (`<id>|fill`) wants confirmed first: a page
    /// the login is not for. None: it fills as it is.
    pub(super) fn cross_pick<'c>(&self, t: &Target, choice: &'c str) -> Option<&'c str> {
        let id = choice.strip_suffix("|fill")?;
        let host = t.host.as_deref().filter(|h| !h.is_empty())?;
        let page = Page {
            host,
            url: t.url.as_deref(),
        };
        let default = self.cfg().autofill.default_match;
        let v = self.vault.lock().unwrap();
        let (_, item) = v.item(id)?;
        (!for_page(item, page, default)).then_some(id)
    }

    /// The answer to the question (`cross:<id>`, `cross_remember:<id>`):
    /// fills only while the bubble asks about that very login.
    pub(super) async fn cross_answer(self: &Arc<Self>, t: &Target, choice: &str) {
        let Some((id, remember)) = parse(choice) else {
            return;
        };
        if self.autofill.lock().unwrap().view != View::Confirm(id.into()) {
            eprintln!("vault: autofill: refused a confirmation the bubble did not ask");
            return;
        }
        match self.autofill_fill(t, &format!("{id}|fill"), true).await {
            Ok(()) if remember => self.cross_remember(t, id).await,
            Ok(()) => {}
            Err(e) => eprintln!("vault: autofill: {e:#}"),
        }
    }

    /// After a confirmed fill with "Remember": the page's origin joins the
    /// login's URIs (its own match rule: the default).
    pub(super) async fn cross_remember(self: &Arc<Self>, t: &Target, id: &str) {
        let Some(origin) = page_origin(t) else { return };
        let links = {
            let v = self.vault.lock().unwrap();
            let Some((_, item)) = v.item(id) else { return };
            let mut links: Vec<Link> = item
                .uris
                .iter()
                .enumerate()
                .map(|(n, uri)| Link {
                    uri: uri.clone(),
                    rule: item.rules.get(n).copied().flatten(),
                })
                .collect();
            if item.uris.iter().any(|u| u.trim_end_matches('/') == origin) {
                return;
            }
            links.push(Link {
                uri: origin,
                rule: None,
            });
            links
        };
        let edit = ItemEdit {
            id: Some(id.to_string()),
            links: Some(links),
            ..Default::default()
        };
        if let Err(e) = self.save_item(edit).await {
            eprintln!("vault: autofill: not remembered: {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers() {
        assert_eq!(parse("cross:p:1"), Some(("p:1", false)));
        assert_eq!(parse("cross_remember:p:1"), Some(("p:1", true)));
        assert_eq!(parse("p:1|fill"), None);
    }
}
