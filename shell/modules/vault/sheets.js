.pragma library

// The vault sheets' words and choices,
// pure. `vault`: the service's VaultInfo (may be null); a sheet: the
// service's `sheet` message ({id, kind, …}).

// An account's tone: the first account primary, the next tertiary, and so
// on (the avatar's and the account chip's colour).
function tone(vault, account) {
    const i = (vault?.accounts ?? []).findIndex(a => a.name === account);
    return i > 0 && i % 2 === 1 ? "tertiary" : "primary";
}

// The account's initial for its avatar.
function initial(name) {
    const s = String(name ?? "").trim();
    return s === "" ? "?" : s[0].toUpperCase();
}

function accountOf(vault, name) {
    return (vault?.accounts ?? []).find(a => a.name === name) ?? null;
}

// VK1's reason line: [glyph, bold words, the rest]. "Spectra launcher" →
// "Spectra launcher" wants to unlock <account>; a full sentence ("x.org
// needs a passkey") keeps its first word bold.
function reason(text, account) {
    const r = String(text ?? "").trim();
    if (r === "")
        return null;
    const icon = /passkey/i.test(r) ? "key" : /ssh/i.test(r) ? "terminal" : /launcher/i.test(r) ? "rocket_launch" : "lock_open";
    const m = r.match(/^(\S+) (needs|wants) (.*)$/);
    if (m)
        return [icon, m[1], " " + m[2] + " " + m[3]];
    return [icon, r, " wants to unlock " + account];
}

// PN1's sections: one per account (the targets' accounts in their order,
// then the others), each with its logins and a "New login" row.
//   [{account, rows: [{id, name, description, icon, isNew}]}]
function saveSections(sheet) {
    const order = [];
    for (const t of sheet?.targets ?? [])
        if (!order.includes(t.account))
            order.push(t.account);
    for (const a of sheet?.accounts ?? [])
        if (!order.includes(a))
            order.push(a);
    return order.map(acc => ({
                account: acc,
                rows: (sheet?.targets ?? []).filter(t => t.account === acc).map(t => ({
                            id: t.id,
                            name: t.name,
                            description: [t.username, t.has_passkey ? "replaces the passkey" : "no passkey yet"].filter(s => s).join(" · "),
                            icon: "key",
                            isNew: false
                        })).concat((sheet?.accounts ?? []).includes(acc) ? [
                    {
                        id: "new:" + acc,
                        name: "New login",
                        description: "“" + (sheet?.rp ?? "") + "”",
                        icon: "add",
                        isNew: true
                    }
                ] : [])
            }));
}

// PN1's first pick: the login whose user name is the passkey's, else the
// first login, else a new login in the first account.
function saveDefault(sheet) {
    const ts = sheet?.targets ?? [];
    const user = String(sheet?.user ?? "").toLowerCase();
    const same = ts.find(t => user !== "" && String(t.username ?? "").toLowerCase() === user);
    if (same)
        return same.id;
    if (ts.length > 0)
        return ts[0].id;
    const a = (sheet?.accounts ?? [])[0];
    return a ? "new:" + a : "";
}

// The account a choice belongs to (`<account>:…` or `new:<account>`).
function choiceAccount(id) {
    const s = String(id ?? "");
    if (s.startsWith("new:"))
        return s.slice(4);
    const i = s.indexOf(":");
    return i < 0 ? s : s.slice(0, i);
}

// WL1: what a key does on the selected login ("" nothing): type,
// password, username, totp. `typing`: [vault.type] enable.
function loginKey(key, mods, row, typing) {
    if (!row)
        return "";
    const ret = key === "return";
    if (ret && mods.ctrl)
        return row.has_totp ? "totp" : "";
    if (ret && mods.shift)
        return row.has_password ? "password" : "";
    if (key === "u" && mods.ctrl)
        return row.has_username ? "username" : "";
    if (ret)
        return typing && (row.has_password || row.has_username) ? "type" : row.has_password ? "password" : "";
    return "";
}

// "482 913" for a 6-digit code.
function spaced(code) {
    const c = String(code ?? "");
    return c.length === 6 ? c.slice(0, 3) + " " + c.slice(3) : c;
}

// --- The finger (FV2, decision 171): `f` is a sheet's `finger` ----------

// The reader listens (or just matched): FV2 shows the print first.
function fingerLive(f) {
    return ["waiting", "reading", "retry", "no_match", "matched"].includes(f?.state ?? "");
}

// The headline under the print. `verb`: "unlock work", "continue", "save",
// "fill" (the bubble: it unlocks).
function fingerTitle(f, verb) {
    switch (f?.state ?? "") {
    case "reading":
        return "Reading…";
    case "retry":
        return ({
                center: "Center your finger on the reader",
                short: "Too short. Try again.",
                remove: "Lift your finger and try again"
            })[f.hint] ?? "Try again";
    case "no_match":
        return "No match. Try again.";
    case "matched":
        return verb.startsWith("unlock") || verb === "fill" ? "Unlocked" : "Verified";
    default:
        return "Touch the reader to " + verb;
    }
}

// "2 tries left" after a no-match, else "".
function fingerTries(f) {
    if ((f?.state ?? "") !== "no_match")
        return "";
    const n = f.tries_left ?? 0;
    return n + (n === 1 ? " try left" : " tries left");
}

// One line when the finger is out for now (typing instead), else "".
function fingerLine(f, pin) {
    const type = pin ? "Type your PIN." : "Type your master password.";
    switch (f?.state ?? "") {
    case "off":
        return "Fingerprint off after 3 tries. " + type;
    case "unavailable":
        // No reader, no finger, no fprintd: nothing said (the service drops
        // the finger from the sheet itself; this is the fallback).
        if (["no_reader", "no_fingers", "no_service"].includes(f.hint))
            return "";
        return (({
                    busy: "The fingerprint reader is busy.",
                    denied: "The fingerprint reader is not allowed here."
                })[f.hint] ?? "The fingerprint reader failed.") + " " + type;
    default:
        return "";
    }
}

// The note while no key is held: [bold, rest], or null.
function fingerNeeds(f, account, pin) {
    if ((f?.state ?? "") !== "needs_unlock")
        return null;
    const what = pin ? "PIN or master password" : "Master password";
    const head = ({
            expired: what + " needed: the fingerprint unlock expired.",
            forgotten: what + " needed once more.",
            tries: what + " needed after 3 tries.",
            sleep: what + " needed once after the sleep."
        })[f.why] ?? what + " needed once after a restart.";
    const h = f.max_age_h ?? 0;
    return [head, "Then your finger unlocks " + account + (h > 0 ? " for up to " + h + " h." : ".")];
}

// The bubble's one line while the finger is out (no key held, off, the
// reader unusable), else "".
function fingerShort(f, pin) {
    if ((f?.state ?? "") !== "needs_unlock")
        return fingerLine(f, pin);
    const h = f.max_age_h ?? 0;
    return "Unlock once, then your finger fills" + (h > 0 ? " for up to " + h + " h." : ".");
}
