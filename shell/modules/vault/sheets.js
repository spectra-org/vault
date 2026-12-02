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
