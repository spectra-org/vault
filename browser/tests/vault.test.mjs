// The extension's pure parts in node (`node --test browser/tests`):
// field kinds, which password a submit means, two-step user names, the
// link's routing and version check.

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

import { Link, VERSION } from "../extension/core/link.js";
import {
    Steps,
    KEEP_MS,
    site,
    where,
} from "../extension/modules/vault/steps.js";

// The classic content scripts in a sandbox; their namespace back.
function content() {
    const ctx = vm.createContext({});
    for (const f of ["field.js", "capture.js"]) {
        const src = readFileSync(
            new URL(`../extension/modules/vault/content/${f}`, import.meta.url),
            "utf8",
        );
        vm.runInContext(src, ctx, { filename: f });
    }
    return ctx.spectraVault;
}

const ns = content();

function input(type, attrs = {}, props = {}) {
    return {
        tagName: "INPUT",
        type,
        name: attrs.name ?? "",
        id: attrs.id ?? "",
        maxLength: props.maxLength ?? -1,
        inputMode: props.inputMode ?? "",
        getAttribute: (n) => attrs[n] ?? null,
    };
}

test("field kinds", () => {
    assert.equal(ns.kindOf(input("password"), false), "password");
    assert.equal(
        ns.kindOf(input("password", { autocomplete: "new-password" }), false),
        "new_password",
    );
    assert.equal(ns.kindOf(input("text"), true), "username");
    assert.equal(
        ns.kindOf(input("email"), false),
        "username",
        "an email field alone: step one",
    );
    assert.equal(
        ns.kindOf(input("text", { autocomplete: "username" }), false),
        "username",
    );
    assert.equal(
        ns.kindOf(input("text", { autocomplete: "one-time-code" }), false),
        "code",
    );
    assert.equal(
        ns.kindOf(input("text", { name: "otp" }, { maxLength: 6 }), false),
        "code",
    );
    assert.equal(
        ns.kindOf(input("text", { name: "postal code" }), false),
        null,
        "not short: no code",
    );
    assert.equal(
        ns.kindOf(input("text", { name: "q" }), false),
        null,
        "a search box",
    );
    assert.equal(ns.kindOf(input("checkbox"), true), null);
    assert.equal(ns.kindOf({ tagName: "TEXTAREA" }, true), null);
    assert.equal(
        ns.kindOf({ ...input("password"), disabled: true }, false),
        null,
    );
});

test("which password a submit means", () => {
    const u = (value) => ({ kind: "username", value });
    const p = (value, kind = "password") => ({ kind, value });
    assert.deepEqual(
        { ...ns.pick([u("alice"), p("pw")]) },
        { username: "alice", password: "pw" },
    );
    assert.deepEqual(
        { ...ns.pick([u("alice"), p("old"), p("new"), p("new")]) },
        {
            username: "alice",
            password: "new",
        },
    );
    assert.deepEqual(
        {
            ...ns.pick([
                u("a"),
                p("old"),
                p("n1", "new_password"),
                p("n1", "new_password"),
            ]),
        },
        { username: "a", password: "n1" },
    );
    assert.deepEqual(
        { ...ns.pick([u("only")]) },
        { username: "only", password: "" },
        "step one",
    );
    assert.deepEqual(
        { ...ns.pick([p(""), u("x")]) },
        { username: "x", password: "" },
    );
    assert.deepEqual(
        { ...ns.pick([p("pw"), u("after")]) },
        { username: "", password: "pw" },
    );
});

test("two-step sign-ins keep the user name on the same site only", () => {
    let now = 1000;
    const s = new Steps(() => now);
    s.remember(1, "https://login.x.org", "alice");
    assert.equal(s.complete(1, "https://x.org", ""), "alice");
    assert.equal(s.complete(1, "https://x.org", "bob"), "bob");
    assert.equal(s.complete(2, "https://x.org", ""), "", "another tab");
    assert.equal(s.complete(1, "https://evil.test", ""), "", "another site");
    now += KEEP_MS + 1;
    assert.equal(s.complete(1, "https://x.org", ""), "", "too late");
    assert.equal(site("https://a.b.c.org:8443/x"), "c.org");
    assert.deepEqual(where("https://x.org:8443/login?next=/a#b"), {
        origin: "https://x.org:8443",
        path: "/login",
    });
    assert.deepEqual(where("about:blank").origin, "null");
});

function fakePort() {
    const p = { sent: [], msg: [], gone: [] };
    p.postMessage = (m) => p.sent.push(m);
    p.onMessage = { addListener: (f) => p.msg.push(f) };
    p.onDisconnect = { addListener: (f) => p.gone.push(f) };
    return p;
}

test("the link says hello, routes by module, reconnects", () => {
    const ports = [];
    const link = new Link((name) => {
        assert.equal(name, "spectra_browser");
        const p = fakePort();
        ports.push(p);
        return p;
    });
    const got = [];
    link.on("vault", (m) => got.push(m));
    link.send("vault", { type: "browser_blur", field: "f" });
    assert.deepEqual(ports[0].sent[0], {
        module: "core",
        type: "hello",
        version: VERSION,
    });
    assert.deepEqual(ports[0].sent[1], {
        type: "browser_blur",
        field: "f",
        module: "vault",
    });
    ports[0].msg[0]({
        module: "core",
        type: "hello",
        version: 1,
        modules: ["vault"],
    });
    ports[0].msg[0]({ module: "vault", type: "browser_fill", req: 1 });
    ports[0].msg[0]({ module: "other", type: "x" });
    assert.deepEqual(link.hostModules, ["vault"]);
    assert.deepEqual(got, [{ module: "vault", type: "browser_fill", req: 1 }]);
    ports[0].gone[0]();
    assert.deepEqual(got.at(-1), { type: "down" });
    link.send("vault", { type: "x" });
    assert.equal(ports.length, 2, "a new port after the host went");
});
