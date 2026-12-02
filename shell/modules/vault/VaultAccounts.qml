pragma Singleton

import QtQuick
import Quickshell
import "."
import "../accounts/accounts.js" as Accounts

// The vault's accounts (the accounts kit's
// provider) in the sheets app: every account of `state.vault.accounts`
// (unlocked, locked, Sign in needed), the running sign-in (`signin`), the
// last test (`check`) and the actions, over the sheets app's own
// connection (SheetsLink: client "sheets", the only client besides the CLI
// the service takes a master password, a PIN or a code from). Data only;
// a typed secret leaves in one request and is not kept.
//   fake: a VaultInfo to show instead (gallery)
Singleton {
    id: root

    property var fake: null
    readonly property var info: fake ?? SheetsLink.vault

    // The kit's shape: status "ok" (unlocked) | "offline" (locked) for the
    // avatar's dot; the vault's own in `lock`.
    readonly property var list: (info?.accounts ?? []).map(a => Object.assign({}, a, {
            enabled: true,
            lock: a.status,
            status: a.status === "unlocked" ? "ok" : "offline",
            host: a.server
        }))
    readonly property var signin: info?.signin ?? null
    readonly property var problems: list.filter(a => a.login === "needed" || (a.error ?? "") !== "")

    function find(name: string): var {
        return list.find(a => a.name === name) ?? null;
    }

    // --- Requests -------------------------------------------------------------

    property int reqSeq: 0
    property var pending: ({})
    function sendReq(type: string, body: var, cb: var): void {
        const req = "v" + (++reqSeq);
        if (fake !== null || !SheetsLink.connected) {
            Qt.callLater(() => cb?.({
                    req: req,
                    ok: false,
                    error: "offline"
                }));
            return;
        }
        pending[req] = cb;
        SheetsLink.send(Object.assign({
            type: type,
            req: req
        }, body));
    }
    Connections {
        target: SheetsLink
        function onAnswered(msg: var): void {
            const cb = root.pending[msg.req];
            delete root.pending[msg.req];
            cb?.(msg);
        }
        function onConnectedChanged(): void {
            if (SheetsLink.connected)
                return;
            const all = root.pending;
            root.pending = {};
            for (const k in all) {
                const cb = all[k];
                cb?.({
                    req: k,
                    ok: false,
                    error: "offline"
                });
            }
        }
        function onDone(op: string, note: string): void {
            if (op === "pin" || op === "lock" || op === "sync" || op === "unlock")
                root.note = {
                    op: op,
                    error: "",
                    text: note
                };
        }
        function onFailed(op: string, error: string): void {
            if (op === "pin" || op === "lock" || op === "sync" || op === "unlock")
                root.note = {
                    op: op,
                    error: error,
                    text: error
                };
        }
    }
    // The last answer to a plain request (pin, lock, sync, unlock).
    property var note: null

    // --- Actions --------------------------------------------------------------

    // form: {kind: "bitwarden", name, server, email, password}.
    function add(form: var, cb: var): void {
        sendReq("account_add", {
            form: form
        }, cb);
    }
    function login(name: string, form: var, cb: var): void {
        sendReq("account_login", {
            account: name,
            form: form
        }, cb);
    }
    // A step's answer: {code} | {field, secret} | {choice}.
    function answer(a: var, cb: var): void {
        sendReq("account_answer", a, cb);
    }
    function cancel(): void {
        sendReq("account_cancel", {}, null);
    }
    function logout(name: string): void {
        sendReq("account_logout", {
            account: name
        }, null);
    }
    function remove(name: string): void {
        sendReq("account_remove", {
            account: name
        }, null);
    }
    property var failedCheck: null
    readonly property var check: failedCheck ?? info?.check ?? null
    function test(form: var): void {
        failedCheck = null;
        const name = (form?.name ?? "").trim();
        sendReq("account_test", {
            form: form
        }, r => {
            if (!r.ok)
                root.failedCheck = {
                    account: name,
                    step: "done",
                    ok: false,
                    problem: r.error === "offline" ? "no_service" : (r.error ?? "server")
                };
        });
    }
    function lock(name: string): void {
        note = null;
        SheetsLink.send({
            type: "lock",
            account: name
        });
    }
    // The vault's own unlock sheet (VK1), here in this process.
    function unlock(name: string): void {
        note = null;
        SheetsLink.send({
            type: "unlock_ask",
            account: name,
            reason: "Vault accounts"
        });
    }
    // Which apps see an account (114): `app` a window class, "" the
    // other apps.
    function setScope(name: string, app: string, on: bool): void {
        SheetsLink.send({
            type: "scope",
            account: name,
            app: app,
            on: on
        });
    }
    // "Use only <name> in <app>?": yes makes it the only account there;
    // either way it is not asked again there.
    function answerSuggestion(name: string, app: string, yes: bool): void {
        SheetsLink.send({
            type: "scope_suggest",
            account: name,
            app: app,
            yes: yes
        });
    }
    function forgetApp(app: string): void {
        SheetsLink.send({
            type: "scope_forget",
            app: app
        });
    }
    function sync(): void {
        note = null;
        SheetsLink.send({
            type: "sync"
        });
    }
    // Sets (pin non-empty) or clears an unlocked account's PIN.
    function setPin(name: string, pin: string): void {
        note = null;
        if (pin !== "")
            SheetsLink.typedSecret = true;
        SheetsLink.send(pin === "" ? {
            type: "pin",
            account: name
        } : {
            type: "pin",
            account: name,
            pin: pin
        });
    }
    function checkLine(c: var): var {
        return Accounts.checkLine(c, {
            server: "Bitwarden",
            warns: {
                unchecked: "The server answers; your email and master password are checked when you sign in."
            },
            problems: {
                wrong_kind: ["That is not a Bitwarden or Vaultwarden server", "Use the address the web vault has."],
                no_service: ["The vault service is not running", "Start it: spectra-vault serve."]
            }
        });
    }

    // --- Words ------------------------------------------------------------------

    function kindIcon(kind: string): string {
        return "key";
    }
    function kindTertiary(kind: string): bool {
        return false;
    }
    function errorText(kind: string): string {
        return Accounts.errorText(kind, {
            auth: "Wrong email or master password",
            needed: "Sign in needed",
            not_allowed: "Only the vault's own window may send this",
            busy: "Another sign-in is running",
            in_config: "Declared in vault.toml: remove it there",
            code: "That code was not accepted",
            offline: "The vault service is not running",
            no_user_key: "SSO or Key Connector accounts are not supported"
        });
    }
    function serverName(a: var): string {
        const s = a?.server ?? "";
        return s === "vault.bitwarden.com" || s === "bitwarden.com" ? "Bitwarden (US)" : s === "vault.bitwarden.eu" || s === "bitwarden.eu" ? "Bitwarden (EU)" : "Vaultwarden or Bitwarden";
    }
    // The account's one state line: {text, tone: ""|"ok"|"primary"|"error"|"warn"}.
    function stateOf(a: var): var {
        if (!a)
            return {
                text: "",
                tone: ""
            };
        if (a.login === "needed")
            return {
                text: "sign-in needed",
                tone: "error"
            };
        if ((a.error ?? "") !== "" && a.lock !== "unlocked")
            return {
                text: a.error,
                tone: "error"
            };
        if (a.lock === "unlocked")
            return {
                text: "unlocked",
                tone: "ok"
            };
        return {
            text: "locked",
            tone: ""
        };
    }
    function needsSignIn(a: var): bool {
        return a?.login === "needed" && a?.auth !== "file";
    }
    function ago(unixS: real): string {
        return Accounts.ago(Date.now(), unixS > 0 ? unixS * 1000 : 0);
    }
}
