pragma Singleton
pragma ComponentBehavior: Bound

import Quickshell
import QtQuick
import "."
import "passwords.js" as P

// The Passwords app's data, over its own connection
// (SheetsLink, client "app"): the list of the open accounts' items with
// folders and collections (asked again whenever the vault's `revision`
// changes), the filter (category, account, folder, search), the selected
// item's detail with its live code, a shown secret (back to hidden after
// 20 s, and when another item is picked), the password history, the editor's
// draft, writes, the generator. Data only; secrets live only in `shown`,
// `history`, the draft and a generated value, never logged.
//   fake: {vault, items, groups, detail, shown, history, draft} to show
//         instead (gallery)
Singleton {
    id: root

    property var fake: null
    readonly property var vault: fake?.vault ?? SheetsLink.vault
    readonly property bool connected: fake !== null || SheetsLink.connected
    readonly property var accounts: vault?.accounts ?? []
    readonly property bool anyUnlocked: accounts.some(a => a.status === "unlocked")
    readonly property bool private_: vault?.private === true

    property var items: []
    property var groups: []
    readonly property var counts: P.counts(items)

    // The filter: one of category / account / folder, plus the search.
    property string category: "all"
    property string account: ""
    property string folder: ""
    property string query: ""
    readonly property var filterArgs: ({
            category: category,
            account: account,
            folder: folder,
            query: query
        })
    readonly property var list: P.filter(items, filterArgs)
    readonly property string title: P.title(filterArgs, groups)

    property string selected: ""
    property var detail: null
    // A secret shown on Show: {field: value}; the history's entries.
    property var shown: ({})
    property var history: []
    property bool historyOpen: false
    // The editor (PD1 in place): null, or {id ("" new), account, kind,
    // name, username, password, totp, notes, links: [{uri, match}],
    // folder, favorite}.
    property var draft: null
    property bool saving: false
    property string error: ""
    // A short line at the foot ("Password copied · clears in 30 s").
    property string note: ""

    signal generated(string req, string value, int bits)
    signal saved(string id)

    function show(cat: string): void {
        category = cat;
        account = "";
        folder = "";
    }
    function showAccount(name: string): void {
        account = name;
        folder = "";
        category = "all";
    }
    function showFolder(id: string): void {
        folder = id;
        account = "";
        category = "all";
    }

    function send(obj: var): void {
        if (fake === null)
            SheetsLink.send(obj);
    }
    function reload(): void {
        send({
            type: "library"
        });
    }

    function select(id: string): void {
        if (selected !== id) {
            hideSecrets();
            history = [];
            historyOpen = false;
            draft = null;
            error = "";
        }
        selected = id;
        if (id === "")
            detail = null;
        else
            send({
                type: "show",
                id: id
            });
    }
    function step(n: int): void {
        select(P.neighbour(list, selected, n));
    }

    function hideSecrets(): void {
        shown = {};
        hideTimer.stop();
    }
    function reveal(field: string): void {
        if (shown[field] !== undefined) {
            const s = Object.assign({}, shown);
            delete s[field];
            shown = s;
            return;
        }
        send({
            type: "reveal",
            id: selected,
            field: field
        });
    }
    function copy(field: string): void {
        send({
            type: "copy",
            id: selected,
            field: field
        });
    }
    function loadHistory(): void {
        historyOpen = !historyOpen;
        if (historyOpen)
            send({
                type: "history",
                id: selected
            });
        else
            history = [];
    }
    function unlock(name: string): void {
        send({
            type: "unlock_ask",
            account: name,
            reason: "Spectra Passwords"
        });
    }
    function sync(): void {
        send({
            type: "sync"
        });
    }
    function lockAll(): void {
        send({
            type: "lock"
        });
    }

    // --- Editing ------------------------------------------------------------

    function startEdit(): void {
        const d = detail;
        if (!d || !d.editable)
            return;
        draft = {
            id: d.row.id,
            account: d.row.account,
            kind: d.row.kind,
            name: d.row.name,
            username: d.username,
            password: null,
            totp: null,
            notes: null,
            links: (d.links ?? []).map(l => ({
                        uri: l.uri,
                        match: l.match ?? null
                    })),
            folder: d.folder_id ?? "",
            favorite: d.row.favorite
        };
        // The secrets come in when the service answers (into the draft).
        send({
            type: "reveal",
            id: d.row.id,
            field: "password"
        });
        if (d.row.has_totp)
            send({
                type: "reveal",
                id: d.row.id,
                field: "totp_key"
            });
        if (d.has_notes)
            send({
                type: "reveal",
                id: d.row.id,
                field: "notes"
            });
    }
    function startNew(kind: string): void {
        const acc = account !== "" ? account : (accounts.find(a => a.status === "unlocked")?.name ?? "");
        draft = {
            id: "",
            account: acc,
            kind: kind,
            name: "",
            username: "",
            password: "",
            totp: "",
            notes: "",
            links: [],
            folder: folder.startsWith(acc + ":") ? folder : "",
            favorite: false
        };
        selected = "";
        detail = null;
        error = "";
    }
    function setDraft(key: string, value: var): void {
        if (draft === null)
            return;
        const d = Object.assign({}, draft);
        d[key] = value;
        draft = d;
    }
    function cancelEdit(): void {
        draft = null;
        error = "";
        hideSecrets();
    }
    property int reqSeq: 0
    property string saveReq: ""
    function save(): void {
        const d = draft;
        if (d === null || saving)
            return;
        if ((d.name ?? "").trim() === "") {
            error = "A name is needed";
            return;
        }
        const item = {
            kind: d.kind,
            name: d.name,
            folder: d.folder,
            favorite: d.favorite,
            links: d.links.filter(l => (l.uri ?? "").trim() !== "")
        };
        if (d.id !== "")
            item.id = d.id;
        else
            item.account = d.account;
        if (d.kind === "login")
            item.username = d.username;
        for (const k of ["password", "totp", "notes"])
            if (d[k] !== null && d[k] !== undefined)
                item[k] = d[k];
        saveReq = "s" + (++reqSeq);
        saving = true;
        error = "";
        send({
            type: "item_save",
            req: saveReq,
            item: item
        });
    }
    function setFavorite(on: bool): void {
        if (detail)
            send({
                type: "item_save",
                req: "f" + (++reqSeq),
                item: {
                    id: detail.row.id,
                    favorite: on
                }
            });
    }
    function remove(purge: bool): void {
        if (selected !== "")
            send({
                type: "item_delete",
                req: "d" + (++reqSeq),
                id: selected,
                purge: purge
            });
    }
    function restore(): void {
        if (selected !== "")
            send({
                type: "item_restore",
                req: "r" + (++reqSeq),
                id: selected
            });
    }
    function generate(options: var): string {
        const req = "g" + (++reqSeq);
        send({
            type: "generate",
            req: req,
            options: options
        });
        return req;
    }

    // --- The service ----------------------------------------------------------

    property real lastRevision: -1
    onVaultChanged: {
        if (fake !== null || vault === null)
            return;
        if (vault.revision !== lastRevision) {
            lastRevision = vault.revision;
            reload();
            if (selected !== "")
                send({
                    type: "show",
                    id: selected
                });
        }
    }
    Connections {
        target: SheetsLink
        enabled: root.fake === null

        function onConnectedChanged(): void {
            if (SheetsLink.connected) {
                root.lastRevision = -1;
                return;
            }
            root.items = [];
            root.groups = [];
            root.detail = null;
            root.hideSecrets();
        }
        function onDone(op: string, note: string): void {
            if (note !== "")
                root.note = note;
        }
        function onFailed(op: string, error: string): void {
            if (op === "show") {
                root.detail = null;
                return;
            }
            root.note = error;
        }
        function onMessage(msg: var): void {
            switch (msg.type) {
            case "library":
                root.items = msg.items ?? [];
                root.groups = msg.groups ?? [];
                if (root.selected !== "" && !root.items.some(i => i.id === root.selected))
                    root.select("");
                break;
            case "detail":
                if (msg.item?.row?.id === root.selected)
                    root.detail = msg.item;
                break;
            case "revealed":
                if (msg.id !== (root.draft?.id ?? root.selected))
                    break;
                if (root.draft !== null && root.draft.id === msg.id) {
                    root.setDraft(msg.field === "totp_key" ? "totp" : msg.field, msg.value);
                } else {
                    const s = Object.assign({}, root.shown);
                    s[msg.field] = msg.value;
                    root.shown = s;
                    hideTimer.restart();
                }
                break;
            case "history":
                if (msg.id === root.selected && root.historyOpen)
                    root.history = msg.entries ?? [];
                break;
            case "item_done":
                if (msg.req === root.saveReq) {
                    root.saving = false;
                    if (msg.ok) {
                        root.draft = null;
                        root.hideSecrets();
                        root.select(msg.id);
                        root.saved(msg.id);
                        root.note = "Saved";
                    } else {
                        root.error = msg.error ?? "Not saved";
                    }
                } else if (!msg.ok) {
                    root.note = msg.error ?? "Did not work";
                }
                break;
            case "generated":
                root.generated(msg.req, msg.value, msg.bits ?? 0);
                break;
            }
        }
    }
    Timer {
        id: hideTimer
        interval: 20000
        onTriggered: root.shown = {}
    }
    // The code ring: the detail's code counts down here and is asked for
    // again when it runs out.
    property int now: 0
    Timer {
        interval: 1000
        repeat: true
        running: root.detail?.code !== undefined && root.detail?.code !== null
        onTriggered: {
            const c = root.detail?.code;
            if (!c)
                return;
            const d = Object.assign({}, root.detail);
            const left = c.left - 1;
            if (left <= 0) {
                root.send({
                    type: "show",
                    id: root.selected
                });
                d.code = Object.assign({}, c, {
                    left: c.period
                });
            } else {
                d.code = Object.assign({}, c, {
                    left: left
                });
            }
            root.detail = d;
        }
    }
    Timer {
        interval: 4000
        running: root.note !== ""
        onTriggered: root.note = ""
    }

    onFakeChanged: {
        if (fake === null)
            return;
        items = fake.items ?? [];
        groups = fake.groups ?? [];
        selected = fake.selected ?? "";
        detail = fake.detail ?? null;
        shown = fake.shown ?? {};
        history = fake.history ?? [];
        historyOpen = (fake.history ?? []).length > 0;
        draft = fake.draft ?? null;
        category = fake.category ?? "all";
        account = fake.account ?? "";
        folder = fake.folder ?? "";
        query = fake.query ?? "";
    }
}
