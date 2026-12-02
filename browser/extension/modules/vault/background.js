// The vault module's background: the content scripts' field and
// sign-in reports go to spectra-vault (through the host) with the tab and
// frame the browser names; the vault's fills go to that frame, only while
// its tab is the active one of the focused window. Nothing is decided
// here: the vault service matches, asks and enforces.

import { Steps, where } from "./steps.js";

const steps = new Steps();

async function fill(m) {
    try {
        const tab = await browser.tabs.get(m.tab);
        if (!tab.active) return { ok: false, error: "not the active tab" };
        const win = await browser.windows.get(tab.windowId);
        if (!win.focused) return { ok: false, error: "not the focused window" };
        const answer = await browser.tabs.sendMessage(
            m.tab,
            {
                type: "fill",
                field: m.field,
                origin: m.origin,
                username: m.username ?? null,
                password: m.password ?? null,
                code: m.code ?? null,
                submit: !!m.submit,
            },
            { frameId: m.frame },
        );
        return answer ?? { ok: false, error: "no answer from the page" };
    } catch (e) {
        return { ok: false, error: String(e?.message ?? e) };
    }
}

function report(link, m, sender) {
    if (sender.id !== browser.runtime.id || !sender.tab) return;
    const at = { tab: sender.tab.id, frame: sender.frameId ?? 0 };
    const { origin, path } = where(sender.url);
    switch (m?.type) {
        case "focus":
            link.send("vault", {
                type: "browser_focus",
                ...at,
                field: m.field,
                origin,
                path,
                kind: m.kind,
            });
            break;
        case "blur":
            link.send("vault", { type: "browser_blur", ...at, field: m.field });
            break;
        case "username":
            steps.remember(at.tab, origin, m.username);
            break;
        case "submit": {
            const username = steps.complete(at.tab, origin, m.username);
            steps.forget(at.tab);
            link.send("vault", {
                type: "browser_submit",
                ...at,
                origin,
                path,
                username,
                password: m.password,
            });
            break;
        }
    }
}

export default {
    name: "vault",
    start(link) {
        browser.runtime.onMessage.addListener((m, sender) => {
            report(link, m, sender);
        });
        browser.tabs.onRemoved.addListener((tab) => steps.forget(tab));
        link.on("vault", async (m) => {
            if (m.type !== "browser_fill") return;
            const r = await fill(m);
            link.send("vault", {
                type: "browser_filled",
                req: m.req,
                ok: !!r.ok,
                error: r.error ?? "",
            });
        });
    },
};
