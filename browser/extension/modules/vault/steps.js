// Multi-step sign-ins (user name on one page, password on the next): the
// user name a tab submitted alone is kept a short while for the password
// that follows on the same site. Pure, so it is tested in node.

export const KEEP_MS = 5 * 60 * 1000;

// The site of an origin: its host's last two labels (enough to join
// `login.x.org` and `x.org`; no public-suffix list).
export function site(origin) {
    try {
        const h = new URL(origin).hostname;
        return h.split(".").slice(-2).join(".");
    } catch {
        return "";
    }
}

export class Steps {
    constructor(now = () => Date.now()) {
        this.now = now;
        this.byTab = new Map();
    }

    remember(tab, origin, username) {
        if (username)
            this.byTab.set(tab, {
                site: site(origin),
                username,
                at: this.now(),
            });
    }

    forget(tab) {
        this.byTab.delete(tab);
    }

    // The user name to save with a password submitted without one.
    complete(tab, origin, username) {
        if (username) return username;
        const k = this.byTab.get(tab);
        if (!k || this.now() - k.at > KEEP_MS || k.site !== site(origin))
            return "";
        return k.username;
    }
}

// Origin and path of a sender's URL (set by the browser, never the page);
// path without query or fragment.
export function where(url) {
    try {
        const u = new URL(url);
        return { origin: u.origin, path: u.pathname };
    } catch {
        return { origin: "null", path: "" };
    }
}
