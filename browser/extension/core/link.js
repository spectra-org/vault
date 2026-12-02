// The native-messaging link to spectra-browser-host: one port,
// opened on first use and again after the host went away. Messages are
// `{module, type, ...}` both ways; `core` is the link's own (hello and
// version), every other module gets its own messages only.

export const HOST = "spectra_browser";
export const VERSION = 1;

export class Link {
    constructor(connect = (name) => browser.runtime.connectNative(name)) {
        this.connect = connect;
        this.port = null;
        this.handlers = new Map();
        this.hostModules = [];
    }

    // `fn(msg)` gets every message of `module` (also `{type: "down"}` when
    // the host went away).
    on(module, fn) {
        this.handlers.set(module, fn);
    }

    send(module, msg) {
        this.open().postMessage({ ...msg, module });
    }

    open() {
        if (this.port) return this.port;
        const port = this.connect(HOST);
        this.port = port;
        port.onMessage.addListener((m) => this.route(m));
        port.onDisconnect.addListener(() => {
            if (this.port !== port) return;
            this.port = null;
            for (const fn of this.handlers.values()) fn({ type: "down" });
        });
        port.postMessage({ module: "core", type: "hello", version: VERSION });
        return port;
    }

    route(m) {
        if (!m || typeof m.module !== "string") return;
        if (m.module === "core") {
            if (m.type === "hello") this.hostModules = m.modules ?? [];
            else if (m.type === "error")
                console.warn(
                    `spectra: the host speaks protocol ${m.version}, this extension ${VERSION}`,
                );
            return;
        }
        this.handlers.get(m.module)?.(m);
    }
}
