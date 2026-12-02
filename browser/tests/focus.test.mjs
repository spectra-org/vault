// The vault module's content script in a fake page: a field that had the
// focus before the script ran (Authelia autofocuses its user name field
// while the page loads) is reported at start, as a focusin would be; one
// in a page that gets the focus only later (a tab loaded in the
// background, the address bar had the keyboard) when the page gets it;
// the same focus is reported once.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

function input(attrs) {
    const el = {
        tagName: "INPUT",
        type: attrs.type ?? "text",
        name: attrs.name ?? "",
        id: attrs.id ?? "",
        maxLength: -1,
        inputMode: "",
        disabled: false,
        readOnly: false,
        isConnected: true,
        getAttribute: (n) => attrs[n] ?? null,
        getBoundingClientRect: () => ({ width: 300, height: 40 }),
    };
    return el;
}

// Listeners by event type, and a way to fire them.
function target() {
    const on = {};
    return {
        addEventListener: (type, fn) => (on[type] ??= []).push(fn),
        fire: (type, e = {}) => (on[type] ?? []).forEach((fn) => fn(e)),
    };
}

// An Authelia-shaped sign-in form; `focused`: the element with the focus.
function page(focused, hasFocus = true) {
    const user = input({
        id: "username-textfield",
        name: "username",
        autocomplete: "username",
    });
    const pass = input({
        id: "password-textfield",
        name: "password",
        type: "password",
        autocomplete: "current-password",
    });
    const form = {
        tagName: "FORM",
        querySelectorAll: () => [user, pass],
    };
    const events = target();
    const document = {
        activeElement: null,
        focused: hasFocus,
        hasFocus: () => document.focused,
        addEventListener: events.addEventListener,
        fire: events.fire,
        querySelectorAll: () => [user, pass],
        user,
        pass,
    };
    for (const el of [user, pass]) {
        el.form = form;
        el.ownerDocument = {
            defaultView: {
                getComputedStyle: () => ({
                    visibility: "visible",
                    display: "block",
                }),
            },
        };
    }
    document.activeElement = { user, pass, none: null }[focused];
    return document;
}

// Runs the content scripts in `document`: the messages they send, and the
// window (to fire its events).
function start(document) {
    const sent = [];
    const window = target();
    let n = 0;
    const ctx = vm.createContext({
        document,
        window,
        crypto: { randomUUID: () => `token-${++n}` },
        browser: {
            runtime: {
                sendMessage: (m) => {
                    sent.push(m);
                    return Promise.resolve();
                },
                onMessage: { addListener: () => {} },
            },
        },
    });
    for (const f of ["field.js", "capture.js", "main.js"]) {
        const src = readFileSync(
            new URL(`../extension/modules/vault/content/${f}`, import.meta.url),
            "utf8",
        );
        vm.runInContext(src, ctx, { filename: f });
    }
    return { sent, window };
}

const run = (document) => start(document).sent;

test("an autofocused user name field is reported at start", () => {
    const sent = run(page("user"));
    assert.deepEqual(
        sent.map((m) => [m.type, m.kind]),
        [["focus", "username"]],
    );
    assert.equal(sent[0].field, "token-1");
});

test("an autofocused password field too", () => {
    assert.deepEqual(
        run(page("pass")).map((m) => m.kind),
        ["password"],
    );
});

test("nothing focused, or the page without the focus: nothing reported", () => {
    assert.deepEqual(run(page("none")), []);
    assert.deepEqual(run(page("user", false)), []);
});

test("a page that gets the focus later reports its focused field then", () => {
    const doc = page("user", false);
    const { sent, window } = start(doc);
    assert.deepEqual(sent, []);
    doc.focused = true;
    window.fire("focus", { target: window });
    assert.deepEqual(
        sent.map((m) => [m.type, m.kind]),
        [["focus", "username"]],
    );
});

test("the same focus is reported once", () => {
    const doc = page("user");
    const { sent, window } = start(doc);
    // Firefox may send both when the window gets the focus back.
    window.fire("focus", { target: window });
    doc.fire("focusin", { target: doc.user });
    assert.equal(sent.length, 1);
    // After its blur the next focus is a new report.
    doc.fire("focusout", { target: doc.user });
    doc.fire("focusin", { target: doc.user });
    assert.deepEqual(
        sent.map((m) => m.type),
        ["focus", "blur", "focus"],
    );
});
