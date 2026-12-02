import Quickshell
import QtQuick
import "vault/keys.js" as K
import "vault/passwords.js" as P
import "vault/fillkey.js" as F

// Tests for the Passwords app's keymap and list logic (105 round 3). Run
// with run.sh (it copies shell/modules/vault/keys.js,
// passwords.js and the shared engine, shell/modules/windows/keymap.js,
// beside it). Prints "KEYS OK <n>" or "KEYS FAIL ..." lines, then quits.
ShellRoot {
    Component.onCompleted: {
        let n = 0;
        let fails = 0;
        function eq(name, got, want) {
            n++;
            const g = JSON.stringify(got), w = JSON.stringify(want);
            if (g !== w) {
                fails++;
                console.log("KEYS FAIL " + name + ": got " + g + " want " + w);
            }
        }
        const C = Qt.ControlModifier;
        const none = {
            field: false
        };
        const field = {
            field: true
        };
        function act(c, ctx) {
            const r = K.step(c, ctx ?? none);
            return r.act === null ? null : [r.act, r.arg ?? null];
        }

        // Keys.
        eq("down next", act("down"), ["select", 1]);
        eq("k previous", act("k"), ["select", -1]);
        eq("/ search", act("/"), ["search", null]);
        eq("ctrl+f search", K.step(K.combo(Qt.Key_F, "\u0006", C), none).act, "search");
        eq("c copies the password", act("c"), ["copy", "password"]);
        eq("u copies the user name", act("u"), ["copy", "username"]);
        eq("t copies the code", act("t"), ["copy", "totp"]);
        eq("r shows", act("r"), ["reveal", null]);
        eq("e edits", act("e"), ["edit", null]);
        eq("enter edits", act("enter"), ["edit", null]);
        eq("f favourite", act("f"), ["favorite", null]);
        eq("delete", act("delete"), ["delete", null]);
        eq("ctrl+n new", act("ctrl+n"), ["new", null]);
        eq("ctrl+b sidebar", act("ctrl+b"), ["sidebar", null]);
        eq("ctrl+l lock", act("ctrl+l"), ["lock", null]);
        eq("? help", act("?"), ["help", null]);
        eq("escape is the window's", act("escape"), null);
        // In a text field only Esc and Ctrl combos act: c types a c, and
        // Ctrl+C stays the field's copy.
        eq("c in a field types", act("c", field), null);
        eq("ctrl+c is the field's", act("ctrl+c", field), null);
        eq("ctrl+f in a field", act("ctrl+f", field), ["search", null]);

        const seen = {};
        for (const e of K.keymap)
            for (const k of e.keys) {
                if (seen[k])
                    eq("key " + k + " twice", e.text, seen[k]);
                seen[k] = e.text;
            }
        const sh = K.sheet();
        eq("sheet groups", sh.map(g => g.title), ["List", "Item", "App"]);
        eq("sheet rows", sh.reduce((a, g) => a + g.rows.length, 0), K.keymap.length);

        // The list (passwords.js).
        const items = [
            {
                id: "p:1",
                account: "p",
                name: "github",
                kind: "login",
                subtitle: "alice",
                host: "github.com",
                has_totp: true,
                passkeys: 1,
                folder: "p:dev",
                collections: []
            },
            {
                id: "p:2",
                account: "p",
                name: "Router",
                kind: "login",
                subtitle: "admin",
                weak: true,
                folder: "",
                collections: []
            },
            {
                id: "w:3",
                account: "w",
                name: "Build key",
                kind: "ssh_key",
                subtitle: "ed25519",
                folder: "",
                collections: ["w:ops"]
            },
            {
                id: "p:4",
                account: "p",
                name: "Old",
                kind: "login",
                deleted: true,
                reused: true,
                folder: "",
                collections: []
            },
            {
                id: "p:5",
                account: "p",
                name: "Ünicode note",
                kind: "note",
                favorite: true,
                folder: "",
                collections: []
            }
        ];
        const c = P.counts(items);
        eq("all leaves Deleted out", c.all, 4);
        eq("passwords", c.passwords, 2);
        eq("passkeys", c.passkeys, 1);
        eq("codes", c.codes, 1);
        eq("ssh", c.ssh, 1);
        eq("notes", c.notes, 1);
        eq("security: live ones only", c.security, 1);
        eq("deleted", c.deleted, 1);
        eq("favourites", c.favorites, 1);
        const ids = f => P.filter(items, f).map(i => i.id);
        eq("sorted, case-insensitive", ids({
            category: "all"
        }), ["w:3", "p:1", "p:2", "p:5"]);
        eq("account", ids({
            category: "all",
            account: "w"
        }), ["w:3"]);
        eq("folder", ids({
            folder: "p:dev"
        }), ["p:1"]);
        eq("collection", ids({
            folder: "w:ops"
        }), ["w:3"]);
        eq("search: name first, then user and host", ids({
            query: "git"
        }), ["p:1"]);
        eq("search by user name", ids({
            query: "admin"
        }), ["p:2"]);
        eq("search a word", ids({
            query: "key"
        }), ["w:3"]);
        eq("deleted category", ids({
            category: "deleted"
        }), ["p:4"]);
        eq("title", P.title({
            category: "security"
        }, []), "Security");
        eq("title folder", P.title({
            folder: "p:dev"
        }, [
            {
                id: "p:dev",
                name: "Dev"
            }
        ]), "Dev");
        eq("neighbour next", P.neighbour(P.filter(items, {}), "p:1", 1), "p:2");
        eq("neighbour clamps", P.neighbour(P.filter(items, {}), "p:5", 1), "p:5");
        eq("neighbour none", P.neighbour(P.filter(items, {}), "", -1), "p:5");
        eq("monogram", P.monogram("  github"), "G");
        eq("monogram unicode", P.monogram("über"), "Ü");
        eq("monogram none", P.monogram("--"), "?");
        eq("hue stable", P.hue("work", 9), P.hue("work", 9));
        eq("date", P.date("2026-10-12T09:00:00.000Z"), "12 Oct 2026");
        eq("rule", P.ruleText(1), "host");
        eq("rule default", P.ruleText(null), "base domain");
        eq("warning", P.warning({
            weak: true,
            reused: true
        }), "Weak and used on other items");

        // The fill key: fills on release, once per key press.
        function keySeq(steps) {
            let s = F.initial(), fired = [];
            for (const [what, at] of steps) {
                const r = F[what](s, at);
                s = r.state;
                if (r.fire)
                    fired.push(at);
            }
            return fired;
        }
        eq("press then release fills on release", keySeq([["press", 1000], ["release", 1300]]), [1300]);
        eq("release only (a release bind)", keySeq([["release", 1000]]), [1000]);
        eq("press alone: nothing until the fallback", keySeq([["press", 1000]]), []);
        eq("fallback without a release", keySeq([["press", 1000], ["timeout", 2500]]), [2500]);
        eq("fallback after the release: once", keySeq([["press", 1000], ["release", 1200], ["timeout", 2500]]), [1200]);
        eq("a doubled release fills once", keySeq([["press", 1000], ["release", 1200], ["release", 1210]]), [1200]);
        eq("a second key press fills again", keySeq([["release", 1000], ["press", 3000], ["release", 3200]]), [1000, 3200]);
        eq("press arms the fallback", F.press(F.initial(), 0).arm, true);

        console.log(fails === 0 ? "KEYS OK " + n : "KEYS FAIL " + fails + " of " + n);
        Qt.quit();
    }
}
