// Which inputs are login fields, from what the page declares: type,
// autocomplete, and as a fallback the field's name words. Never the value.
// Classic script (content scripts share one namespace): adds to
// `globalThis.spectraVault`.
(function (ns) {
    const TEXT = new Set(["", "text", "email", "tel", "number"]);
    const CODE =
        /one[-_ ]?time|\botp\b|totp|2fa|mfa|verification|authenticator|security[-_ ]?code|\bcode\b/i;
    const USER = /user|login|e-?mail|account|identifier/i;

    function attr(el, n) {
        return (el.getAttribute?.(n) ?? "").toLowerCase();
    }

    function words(el) {
        return [
            el.name,
            el.id,
            attr(el, "placeholder"),
            attr(el, "aria-label"),
        ].join(" ");
    }

    ns.isInput = (el) => !!el && el.tagName === "INPUT";

    ns.textLike = (el) =>
        ns.isInput(el) && TEXT.has((el.type ?? "").toLowerCase());

    ns.isPassword = (el) =>
        ns.isInput(el) && (el.type ?? "").toLowerCase() === "password";

    // "username" | "password" | "new_password" | "code" | null.
    // `passwordNear`: a password field in the same form (or page).
    ns.kindOf = (el, passwordNear) => {
        if (!ns.isInput(el) || el.disabled || el.readOnly) return null;
        const ac = attr(el, "autocomplete").split(/\s+/);
        if (ns.isPassword(el))
            return ac.includes("new-password") ? "new_password" : "password";
        if (!ns.textLike(el)) return null;
        if (ac.includes("one-time-code")) return "code";
        if (ac.includes("username") || ac.includes("email")) return "username";
        if (passwordNear) return "username";
        const w = words(el);
        const short =
            el.inputMode === "numeric" ||
            (el.maxLength > 0 && el.maxLength <= 10);
        if (CODE.test(w) && short) return "code";
        if (USER.test(w) || (el.type ?? "").toLowerCase() === "email")
            return "username";
        return null;
    };
})((globalThis.spectraVault ??= {}));
