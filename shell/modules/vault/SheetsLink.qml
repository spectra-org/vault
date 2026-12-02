pragma Singleton

import Quickshell
import QtQuick
import "../../core"

// The sheets app's and the Passwords app's own connection to the vault
// service (ServiceLink): `hello` as client "sheets" (or "app"), so it
// gets the questions (`sheet`, `sheet_gone`, `accounts_open`) and may send
// what carries a secret (`sheet_answer`, `account_*`). Data only. Nothing
// it sends or gets is logged; a typed secret leaves in one `send` and is
// not kept.
//   vault:     the service's state (null while not connected)
//   queue:     the open sheets in order [{id, kind, …}]; current: the first
//   busy:      ids answered and waiting for the service
//   typedSecret: a secret was typed in this process (it quits once the
//              sheets are done)
//   answer(id, a), send(obj), connected
//   accountsOpen(), searchOpen(), answered(msg) (a `vault_done`), done(op, note) and
//   failed(op, error) (answers to this client: pin, lock, sync, unlock)
Singleton {
    id: root

    readonly property bool connected: link.connected
    property var vault: null
    property var queue: []
    // The autofill bubble (AF1, `kind` "autofill"): beside the queue, never
    // modal; null while none.
    property var bubble: null
    // A short note (`kind` "hint", e.g. the fill key's "No login field
    // here"): beside the queue, no keyboard, gone with its sheet_gone.
    property var hint: null
    // The save offer (SV1, `kind` "save_login", 115): beside the queue too,
    // never modal, no keyboard; null while none.
    property var saveLogin: null
    readonly property var current: queue.length > 0 ? queue[0] : null
    property var busy: ({})
    readonly property bool currentBusy: current !== null && busy[current.id] === true
    property bool typedSecret: false
    // Which client this is: "app" in the Passwords app (SPECTRA_VAULT_APP=1), else "sheets". Both may send secrets.
    readonly property bool inApp: Quickshell.env("SPECTRA_VAULT_APP") === "1"

    // The app starts the service when none answers.
    function ensure(): void {
        link.start();
    }

    signal accountsOpen
    signal searchOpen
    signal answered(var msg)
    // Anything else the service sends this client (the Passwords app's
    // replies: library, detail, revealed, item_done, history, generated).
    signal message(var msg)
    signal done(string op, string note)
    signal failed(string op, string error)

    function send(obj: var): void {
        link.send(obj);
    }

    // Answers sheet `id`: {ok, choice, secret, method, remember}.
    function answer(id: int, a: var): void {
        if ((a.secret ?? "") !== "")
            typedSecret = true;
        send(Object.assign({
            type: "sheet_answer",
            id: id
        }, a));
        const b = Object.assign({}, busy);
        b[id] = true;
        busy = b;
    }

    function unbusy(id: int): void {
        if (busy[id] === undefined)
            return;
        const b = Object.assign({}, busy);
        delete b[id];
        busy = b;
    }

    function drop(id: int): void {
        queue = queue.filter(s => s.id !== id);
        unbusy(id);
    }

    function sheet(msg: var): void {
        if (msg.kind === "hint") {
            hint = msg;
            return;
        }
        if (msg.kind === "save_login")
            saveLogin = msg;
        else if (msg.kind === "autofill")
            bubble = msg;
        else {
            // The same id again: the last answer failed (its error).
            const i = queue.findIndex(s => s.id === msg.id);
            const q = queue.slice();
            if (i >= 0)
                q[i] = msg;
            else
                q.push(msg);
            queue = q;
        }
        unbusy(msg.id);
    }

    ServiceLink {
        id: link
        app: "vault"
        label: "vault sheets"
        binEnv: "SPECTRA_VAULT"
        client: root.inApp ? "app" : "sheets"
        retryMs: 1000
        onLost: {
            root.vault = null;
            root.queue = [];
            root.bubble = null;
            root.saveLogin = null;
            root.busy = {};
        }
        onMessage: msg => {
            switch (msg.type) {
            case "bye":
                root.vault = null;
                root.queue = [];
                root.bubble = null;
                root.hint = null;
                root.saveLogin = null;
                break;
            case "state":
                root.vault = msg.vault ?? null;
                break;
            case "sheet":
                root.sheet(msg);
                break;
            case "sheet_gone":
                if (root.bubble?.id === msg.id)
                    root.bubble = null;
                if (root.hint?.id === msg.id)
                    root.hint = null;
                if (root.saveLogin?.id === msg.id)
                    root.saveLogin = null;
                root.drop(msg.id);
                break;
            case "accounts_open":
                root.accountsOpen();
                break;
            case "search_open":
                root.searchOpen();
                break;
            case "vault_done":
                root.answered(msg);
                break;
            case "done":
                root.done(msg.op ?? "", msg.note ?? "");
                break;
            case "failed":
                root.failed(msg.op ?? "", msg.error ?? "");
                break;
            default:
                root.message(msg);
                break;
            }
        }
    }
}
