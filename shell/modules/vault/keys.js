.pragma library
.import "../windows/keymap.js" as Km

// The Passwords app's keymap: one table, read by the key
// handler (PasswordsContent) and the cheat sheet (?), so the sheet never
// drifts from what the keys do. The engine (combos, the text-field rule,
// the sheet) is shared with music and calendar: modules/windows/keymap.js.
// Pure functions: tools/vault-keys-test runs them.

const groups = [
    {
        id: "list",
        title: "List"
    },
    {
        id: "item",
        title: "Item"
    },
    {
        id: "app",
        title: "App"
    }
];

const keymap = [
    {
        group: "list",
        act: "select",
        arg: -1,
        keys: ["up", "k"],
        text: "Previous item"
    },
    {
        group: "list",
        act: "select",
        arg: 1,
        keys: ["down", "j"],
        text: "Next item"
    },
    {
        group: "list",
        act: "search",
        keys: ["/", "ctrl+f"],
        text: "Search"
    },
    {
        group: "list",
        act: "new",
        keys: ["ctrl+n"],
        text: "New login"
    },
    {
        group: "item",
        act: "copy",
        arg: "password",
        keys: ["c"],
        text: "Copy the password"
    },
    {
        group: "item",
        act: "copy",
        arg: "username",
        keys: ["u"],
        text: "Copy the user name"
    },
    {
        group: "item",
        act: "copy",
        arg: "totp",
        keys: ["t"],
        text: "Copy the code"
    },
    {
        group: "item",
        act: "reveal",
        keys: ["r"],
        text: "Show or hide the password"
    },
    {
        group: "item",
        act: "edit",
        keys: ["e", "enter"],
        text: "Edit"
    },
    {
        group: "item",
        act: "favorite",
        keys: ["f"],
        text: "Favourite on / off"
    },
    {
        group: "item",
        act: "delete",
        keys: ["delete"],
        text: "Move to Deleted"
    },
    {
        group: "item",
        keys: ["ctrl+enter"],
        text: "Save (editor)"
    },
    {
        group: "app",
        act: "sidebar",
        keys: ["ctrl+b"],
        text: "Sidebar on / off"
    },
    {
        group: "app",
        act: "sync",
        keys: ["ctrl+s"],
        text: "Sync now"
    },
    {
        group: "app",
        act: "lock",
        keys: ["ctrl+l"],
        text: "Lock every account"
    },
    {
        group: "app",
        act: "help",
        keys: ["?"],
        text: "These keys"
    },
    {
        group: "app",
        keys: ["escape"],
        text: "Close: menu, editor, search, selection"
    }
];

function combo(key, text, mods) {
    return Km.combo(key, text, mods);
}
function find(c) {
    return Km.find(keymap, c);
}
// One key press: {act, arg, pending, eat} (keymap.js step(); no chords).
function step(c, ctx) {
    return Km.step(keymap, "", c, ctx);
}
function caps(k) {
    return Km.caps(k);
}
// The cheat sheet: [{title, rows: [{keys: [caps(k)], text}]}].
function sheet() {
    return Km.sheet(groups, keymap);
}
