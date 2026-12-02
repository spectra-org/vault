.pragma library

// The Passwords app's list logic (PA1): the sidebar's
// categories, which items each shows, search and order, words for dates
// and warnings. Pure functions over the service's `library` items
// ({id, account, name, kind, subtitle, host, has_totp, favorite, folder,
// collections, deleted, passkeys, weak, reused, revised}); tools/
// vault-keys-test runs them.

// The categories, in the sidebar's order. `later`: drawn dim, not built.
const categories = [
    {
        id: "all",
        icon: "key",
        text: "All items"
    },
    {
        id: "passwords",
        icon: "password",
        text: "Passwords"
    },
    {
        id: "passkeys",
        icon: "passkey",
        text: "Passkeys"
    },
    {
        id: "codes",
        icon: "timer",
        text: "Codes"
    },
    {
        id: "cards",
        icon: "credit_card",
        text: "Cards"
    },
    {
        id: "notes",
        icon: "sticky_note_2",
        text: "Notes"
    },
    {
        id: "identities",
        icon: "badge",
        text: "Identities"
    },
    {
        id: "ssh",
        icon: "terminal",
        text: "SSH keys"
    },
    {
        id: "security",
        icon: "shield",
        text: "Security"
    },
    {
        id: "deleted",
        icon: "delete",
        text: "Deleted"
    }
];

// Whether `it` belongs in category `cat`.
function inCategory(it, cat) {
    if (cat === "deleted")
        return it.deleted === true;
    if (it.deleted)
        return false;
    switch (cat) {
    case "passwords":
        return it.kind === "login";
    case "passkeys":
        return (it.passkeys ?? 0) > 0;
    case "codes":
        return it.has_totp === true;
    case "cards":
        return it.kind === "card";
    case "notes":
        return it.kind === "note";
    case "identities":
        return it.kind === "identity";
    case "ssh":
        return it.kind === "ssh_key";
    case "security":
        return it.weak === true || it.reused === true;
    case "favorites":
        return it.favorite === true;
    default:
        return true;
    }
}

// Counts per category: {all: n, …}.
function counts(items) {
    const out = {};
    for (const c of categories)
        out[c.id] = 0;
    out.favorites = 0;
    for (const it of items ?? [])
        for (const id in out)
            if (inCategory(it, id))
                out[id]++;
    return out;
}

// The search's tier (0 best), -1: no match.
function tier(it, needle) {
    if (needle === "")
        return 0;
    const n = (it.name ?? "").toLowerCase();
    if (n.startsWith(needle))
        return 0;
    if (n.split(/[^a-z0-9\u00c0-\uffff]+/).some(w => w.startsWith(needle)))
        return 1;
    if (n.includes(needle))
        return 2;
    if ((it.subtitle ?? "").toLowerCase().includes(needle) || (it.host ?? "").toLowerCase().includes(needle))
        return 3;
    return -1;
}

// The list: in the category, the account and the folder (each "" for
// any), matching `query`; by search tier, then name (case-insensitive).
function filter(items, f) {
    const needle = String(f.query ?? "").trim().toLowerCase();
    return (items ?? []).map(it => ({
                it: it,
                t: tier(it, needle)
            })).filter(r => r.t >= 0 && inCategory(r.it, f.category || "all")).filter(r => !f.account || r.it.account === f.account).filter(r => !f.folder || r.it.folder === f.folder || (r.it.collections ?? []).includes(f.folder)).sort((a, b) => a.t - b.t || a.it.name.toLowerCase().localeCompare(b.it.name.toLowerCase()) || a.it.id.localeCompare(b.it.id)).map(r => r.it);
}

// The title over the list for a filter.
function title(f, groups) {
    if (f.folder) {
        const g = (groups ?? []).find(x => x.id === f.folder);
        return g ? g.name : "Folder";
    }
    if (f.account)
        return f.account;
    return (categories.find(c => c.id === f.category) ?? categories[0]).text;
}

// The next item after `id` in `list` by `step` (clamped); the first
// without one.
function neighbour(list, id, step) {
    if (list.length === 0)
        return "";
    const i = list.findIndex(x => x.id === id);
    if (i < 0)
        return list[step < 0 ? list.length - 1 : 0].id;
    return list[Math.max(0, Math.min(list.length - 1, i + step))].id;
}

// One letter for the avatar.
function monogram(name) {
    const m = String(name ?? "").trim().match(/[A-Za-z0-9\u00c0-\uffff]/);
    return m ? m[0].toUpperCase() : "?";
}

// A stable index into a palette of `n` colours for a name.
function hue(name, n) {
    let h = 0;
    for (const ch of String(name ?? ""))
        h = (h * 31 + ch.codePointAt(0)) >>> 0;
    return n > 0 ? h % n : 0;
}

const months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

// "12 Oct 2026" from RFC 3339 ("" stays "").
function date(rfc) {
    const m = String(rfc ?? "").match(/^(\d{4})-(\d{2})-(\d{2})/);
    if (!m)
        return "";
    return Number(m[3]) + " " + months[Number(m[2]) - 1] + " " + m[1];
}

// The match rule's words (Bitwarden's numbers; null the default).
function ruleText(rule) {
    return ["base domain", "host", "starts with", "exact", "regular expression", "never"][rule] ?? "base domain";
}

// The detail's warning line, "" none.
function warning(d) {
    if (d.weak && d.reused)
        return "Weak and used on other items";
    if (d.reused)
        return "Used on other items";
    if (d.weak)
        return "Weak password";
    return "";
}
