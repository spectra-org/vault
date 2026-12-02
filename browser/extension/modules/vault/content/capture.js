// What a submitted sign-in holds: the password the page took and the
// user name with it. `pick` is pure (tested in node); the rest reads the
// form (or the page, for forms without a <form>). Values are read only at
// a submit, and leave only for the vault.
(function (ns) {
    ns.visible = (el) => {
        if (!el || !el.isConnected) return false;
        const r = el.getBoundingClientRect?.();
        if (!r || r.width <= 0 || r.height <= 0) return false;
        const s = el.ownerDocument?.defaultView?.getComputedStyle?.(el);
        return !s || (s.visibility !== "hidden" && s.display !== "none");
    };

    // The form a field belongs to, else its document.
    ns.scope = (el) =>
        el?.form ?? el?.closest?.("form") ?? el?.ownerDocument ?? document;

    ns.passwordNear = (el) =>
        [...ns.scope(el).querySelectorAll("input")].some(
            (i) => ns.isPassword(i) && ns.visible(i),
        );

    // `fields`: the scope's inputs in document order as
    // `{kind, value}` (kind from `kindOf`, null for others).
    // Returns `{username, password}` ("" when none): with new-password
    // fields the new one (a change: current, new, confirm), else the first.
    ns.pick = (fields) => {
        const pw = fields.filter(
            (f) =>
                (f.kind === "password" || f.kind === "new_password") && f.value,
        );
        const fresh = pw.filter((f) => f.kind === "new_password");
        let chosen = null;
        if (fresh.length) chosen = fresh[0];
        else if (pw.length === 3) chosen = pw[1];
        else if (pw.length) chosen = pw[0];
        const before = chosen
            ? fields.slice(0, fields.indexOf(chosen))
            : fields;
        const users = before.filter((f) => f.kind === "username" && f.value);
        const username = (
            users.length ? users[users.length - 1].value : ""
        ).trim();
        return { username, password: chosen ? chosen.value : "" };
    };

    // The sign-in in the scope of `el` (a form, a field, a button).
    ns.credentials = (el) => {
        const scope = el?.tagName === "FORM" ? el : ns.scope(el);
        const inputs = [...scope.querySelectorAll("input")].filter(
            (i) => ns.visible(i) || i.value,
        );
        const near = inputs.some((i) => ns.isPassword(i));
        return ns.pick(
            inputs.map((i) => ({
                kind: ns.kindOf(i, near),
                value: i.value ?? "",
            })),
        );
    };
})((globalThis.spectraVault ??= {}));
