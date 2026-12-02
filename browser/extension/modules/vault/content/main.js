// The vault module in each frame: reports the login field that gets
// the focus (a random token per element, its kind) and its blur, catches
// submitted sign-ins, and fills what the vault sends, only into the field
// it was for while that field still has the focus in this frame.
(function (ns) {
    if (ns.started) return;
    ns.started = true;

    const tokens = new WeakMap();
    let reported = null;
    let lastSent = { key: "", at: 0 };

    function token(el) {
        let t = tokens.get(el);
        if (!t) {
            t = crypto.randomUUID();
            tokens.set(el, t);
        }
        return t;
    }

    // The element with the focus, through open shadow roots.
    function active() {
        let el = document.activeElement;
        while (el?.shadowRoot?.activeElement) el = el.shadowRoot.activeElement;
        return el;
    }

    function send(m) {
        browser.runtime.sendMessage(m).catch(() => {});
    }

    function blur() {
        if (!reported) return;
        send({ type: "blur", field: token(reported) });
        reported = null;
    }

    function focused(el) {
        if (el === reported) return;
        const kind = ns.visible(el) ? ns.kindOf(el, ns.passwordNear(el)) : null;
        if (!kind) return blur();
        if (reported && reported !== el) blur();
        reported = el;
        send({ type: "focus", field: token(el), kind });
    }

    // The field with the focus now, if the page has it.
    function current() {
        if (document.hasFocus() && ns.isInput(active())) focused(active());
    }

    document.addEventListener(
        "focusin",
        (e) => focused(e.composedPath?.()[0] ?? e.target),
        true,
    );

    // A field focused before this script ran (an autofocused user name
    // field) gets no focusin: reported now, or when the page gets the
    // focus (a tab loaded in the background, the address bar had it).
    current();
    window.addEventListener("focus", (e) => {
        if (e.target === window) current();
    });

    document.addEventListener(
        "focusout",
        (e) => {
            const el = e.composedPath?.()[0] ?? e.target;
            if (el === reported) blur();
        },
        true,
    );

    // A sign-in leaves: the password with its user name; a user name alone
    // (the first step of a two-page sign-in) is kept by the background.
    function caught(from) {
        const c = ns.credentials(from);
        const key = `${c.username}\u0000${c.password}`;
        const now = Date.now();
        if (key === lastSent.key && now - lastSent.at < 2000) return;
        lastSent = { key, at: now };
        if (c.password)
            send({
                type: "submit",
                username: c.username,
                password: c.password,
            });
        else if (c.username) send({ type: "username", username: c.username });
    }

    document.addEventListener("submit", (e) => caught(e.target), true);
    document.addEventListener(
        "keydown",
        (e) => {
            const el = e.composedPath?.()[0] ?? e.target;
            if (
                e.key === "Enter" &&
                ns.isInput(el) &&
                ns.kindOf(el, ns.passwordNear(el))
            )
                caught(el);
        },
        true,
    );
    document.addEventListener(
        "click",
        (e) => {
            const el = (e.composedPath?.()[0] ?? e.target)?.closest?.(
                'button, input[type="submit"], input[type="button"], [role="button"]',
            );
            if (!el) return;
            const type = (el.getAttribute("type") ?? "submit").toLowerCase();
            if (el.tagName === "BUTTON" && type !== "submit" && !el.form)
                return;
            caught(el);
        },
        true,
    );

    function set(el, value) {
        el.focus();
        el.value = value;
        el.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
        el.dispatchEvent(new Event("change", { bubbles: true }));
    }

    // The field for the other half of a login, in the same scope.
    function other(el, wantPassword) {
        const inputs = [...ns.scope(el).querySelectorAll("input")].filter(
            ns.visible,
        );
        const near = inputs.some(ns.isPassword);
        const i = inputs.indexOf(el);
        const ordered = wantPassword
            ? inputs.slice(i + 1)
            : inputs.slice(0, i).reverse();
        return ordered.find((f) => {
            const k = ns.kindOf(f, near);
            return wantPassword
                ? k === "password" || k === "new_password"
                : k === "username";
        });
    }

    function fill(m) {
        if (location.origin !== m.origin)
            return { ok: false, error: "the frame's origin changed" };
        if (!document.hasFocus())
            return { ok: false, error: "the page has no focus" };
        const el = active();
        if (!el || tokens.get(el) !== m.field || !ns.visible(el))
            return { ok: false, error: "the focus moved" };
        if (m.code != null) {
            set(el, m.code);
        } else if (ns.isPassword(el)) {
            if (m.password != null) set(el, m.password);
            const u = m.username != null && other(el, false);
            if (u && !u.value) set(u, m.username);
            el.focus();
        } else {
            if (m.username != null) set(el, m.username);
            const p = m.password != null && other(el, true);
            if (p) set(p, m.password);
        }
        if (m.submit) {
            const form = el.form ?? el.closest?.("form");
            if (form?.requestSubmit) form.requestSubmit();
        }
        return { ok: true };
    }

    browser.runtime.onMessage.addListener((m) => {
        if (m?.type === "fill") return Promise.resolve(fill(m));
    });
})((globalThis.spectraVault ??= {}));
