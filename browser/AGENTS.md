# browser: notes for agents
Read the root AGENTS.md first; this file adds the rules for browser. Tier: experimental.

## Rules
- The browser extension (Firefox/Zen, MV3, gecko id `browser@spectra-org.github.io`; keep the id, a new one is a new add-on) and its native-messaging host `spectra-browser-host` (`crates/browser-host`, kit only, relays to the vault socket as client `browser`): `extension/core` (link, module list) + one folder per feature (`modules/vault`, `modules/theme`; modular inside, nothing switches modules), `nix/` (`.#spectra-browser`, `.#spectra-browser-xpi`, hm `programs.spectra.vault.browser`, homeManagerModules.spectra-browser), `signed/` (AMO-signed XPIs), `docs/protocol.md` (v1).
- The host is kit only and never links vault-core (117); Spectra never links anything of this app (no core crate). The repo boundaries enforce it (145).
- The extension is only a sensor and actuator: all UI and every decision stay in `spectra-vault`. A password leaves the vault only for a fill the user chose, for a login whose URIs match the field's frame origin, into the field that still has the focus, in the focused browser window; the extension checks again (active tab, focused window, same frame origin, same element).
- A `browser` client may only report fields and sign-ins: no list, search, reveal, quit. Nothing is saved without the user's click; nothing while sharing.
- **Live checks: NEVER the user's Zen/Firefox, profiles or `~/.mozilla`.**
- **Signing only by the user** (`tools/browser-ext/sign.sh`, their AMO keys); never commit keys. A new version needs a version bump in `extension/manifest.json` and a signed XPI in `signed/`.
- The extension is JS formatted by prettier, not qmlformat.

## Gotchas
- Zen and release Firefox load only signed add-ons; `xpi.nix` uses the signed XPI from `signed/` when one matches the version, else the unsigned build.
- The bubble's place still comes from AT-SPI: `programs.spectra.vault.autofill.enable` stays on for Zen.
- The user's Bitwarden extension must have its own save prompt and inline menu off, or two prompts appear.
- The native port opens on first use and again after a drop; the hello is versioned.
- The host finds the vault socket beside `SPECTRA_SOCKET` like the services do (servicekit paths).

## Live test
1. `nix develop -c node --test browser/tests/*.test.mjs`.
2. `nix develop -c tools/browser-ext/test.sh` (headless Firefox, own HOME and profile, private D-Bus, fake vault serving a login page).
3. Gallery page SaveLogin for the vault's save sheet: `nix develop -c spectra-org/shell/tools/gallery/render.sh <out> all SaveLogin`.
Details: [shell: docs/running.md](https://github.com/spectra-org/shell/blob/master/docs/running.md) (browser extension).
