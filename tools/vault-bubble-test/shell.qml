//@ pragma UseQApplication
import Quickshell
import QtQuick
import "shell/designs/minimal/vault/sheets"

// The autofill bubble's rows, off-screen (105): each row's click handler
// answers what the service expects (a login: "<id>|fill", "Unlock work…":
// "ask_unlock:work", "Other logins…": "other", "Passwords": "app");
// "Other logins…" answered with the service's expanded sheet grows the
// list in place, the search filters every login, Enter fills the hit.
// Run with run.sh; prints "BUBBLE OK <n>" or "BUBBLE FAIL ..." lines.
ShellRoot {
    id: root

    function row(id, name, sub, account) {
        return {
            id: id,
            account: account,
            name: name,
            kind: "login",
            subtitle: sub,
            host: "",
            has_password: true,
            has_username: true,
            has_totp: false,
            matched: true,
            favorite: false
        };
    }
    readonly property var base: ({
            id: 1,
            kind: "autofill",
            app: "zen",
            host: "auth.example.org",
            x: 0,
            y: 0,
            w: 300,
            h: 40,
            field: "username",
            choices: [row("p:1", "SSO", "alice", "personal")],
            code: null,
            code_item: "",
            code_id: "",
            locked: "",
            pin: false,
            passkey: "",
            keyboard: false,
            error: "",
            more: 3,
            hint: "",
            unlock: [
                {
                    name: "work",
                    pin: true
                }
            ],
            expanded: false,
            all: []
        })
    readonly property var expandedSheet: Object.assign({}, base, {
        keyboard: true,
        expanded: true,
        more: 0,
        choices: [row("p:1", "SSO", "alice", "personal"), row("p:2", "cloud", "alice", "personal"), row("p:3", "git", "alice", "personal"), row("p:4", "immich", "alice", "personal")],
        all: [row("p:1", "SSO", "alice", "personal"), row("p:2", "cloud", "alice", "personal"), row("p:3", "git", "alice", "personal"), row("p:4", "immich", "alice", "personal"), row("p:9", "Bank", "alice@bank", "personal")]
    })

    property var answers: []

    FloatingWindow {
        implicitWidth: 400
        implicitHeight: 700
        color: "black"

        AutofillBubble {
            id: bubble
            width: implicitWidth
            height: implicitHeight
            focus: true
            sheet: root.base
            onAnswered: a => root.answers = root.answers.concat([a])
        }
    }

    // Rows with a click handler under `item` (ListRows: they have `clicked`
    // and `modelData`), ListViews' delegates included.
    function found(item) {
        let out = [];
        for (const c of item.children ?? []) {
            if (c.clicked !== undefined && c.modelData !== undefined && c.visible)
                out.push(c);
            out = out.concat(found(c));
        }
        return out;
    }
    // Top to bottom, as shown.
    function rows(item) {
        return found(item).sort((a, b) => a.mapToItem(bubble, 0, 0).y - b.mapToItem(bubble, 0, 0).y);
    }
    function label(r) {
        const m = r.modelData;
        if (typeof m[2] === "string")
            return m[2];
        return m.id !== undefined ? "row " + m.id : "unlock " + m.name;
    }

    property int n: 0
    property int fails: 0
    function eq(name, got, want) {
        n++;
        const g = JSON.stringify(got), w = JSON.stringify(want);
        if (g !== w) {
            fails++;
            console.log("BUBBLE FAIL " + name + ": got " + g + " want " + w);
        }
    }
    function click(which) {
        const r = rows(bubble).find(r => label(r) === which);
        if (!r) {
            fails++;
            console.log("BUBBLE FAIL no row " + which + " in " + JSON.stringify(rows(bubble).map(label)));
            return null;
        }
        answers = [];
        r.clicked();
        return answers[0]?.choice ?? null;
    }

    Timer {
        interval: 300
        running: true
        onTriggered: {
            const eq = root.eq, click = root.click;
            eq("rows", root.rows(bubble).map(root.label), ["row p:1", "unlock work", "other", "app"]);
            eq("a login fills", click("row p:1"), "p:1|fill");
            eq("unlock row", click("unlock work"), "ask_unlock:work");
            eq("other logins", click("other"), "other");
            eq("passwords", click("app"), "app");
            // The service answers "other" with the expanded sheet (same id).
            bubble.sheet = root.expandedSheet;
            step2.start();
        }
    }
    Timer {
        id: step2
        interval: 300
        onTriggered: {
            const eq = root.eq, click = root.click;
            eq("expanded in place", root.rows(bubble).map(root.label), ["row p:1", "row p:2", "row p:3", "row p:4", "unlock work", "app"]);
            eq("no Other logins once open", root.rows(bubble).some(r => root.label(r) === "other"), false);
            eq("a collapsed match fills", click("row p:3"), "p:3|fill");
            // Typing searches every login.
            bubble.query = "bank";
            step3.start();
        }
    }
    Timer {
        id: step3
        interval: 300
        onTriggered: {
            const eq = root.eq;
            eq("search", root.rows(bubble).filter(r => root.label(r).startsWith("row")).map(root.label), ["row p:9"]);
            root.answers = [];
            bubble.pick(bubble.current);
            eq("Enter fills the hit", root.answers[0]?.choice ?? null, "p:9|fill");
            console.log(root.fails === 0 ? "BUBBLE OK " + root.n : "BUBBLE FAILED " + root.fails + "/" + root.n);
            Qt.quit();
        }
    }
}
