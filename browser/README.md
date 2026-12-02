# Spectra browser extension

Spectra's WebExtension for Firefox-family browsers (Zen, Firefox; decision
115) and its native-messaging host. The extension is only a sensor and an
actuator for the vault: it says which login field has the focus (its frame
origin and kind), fills the login you pick in the vault's bubble straight
into the page (DOM, no typing), and catches sign-ins so the vault can offer
"Save login?". All UI (the AF1 bubble, the SV1 save sheet) and every
decision stay in `spectra-vault` (this repo); the extension shows nothing
of its own.

## How it works now

- Data flow: the page (content script `modules/vault/content/`) → the extension's background (`core/link.js`, one native port) → `spectra-browser-host` (started by the browser over stdio, 4-byte length + JSON) → the vault socket as client `browser` → the vault's bubble and sheets (this repo).
- The host routes by module; the vault module's lines are relayed raw, so the host links nothing of the vault (kit only: `spectra-servicekit` for paths).
- With a live extension session for the focused window's pid, the vault takes frame origin, field kind and the fill (by DOM) from it; without one (no extension, Chromium, Electron) the AT-SPI autofill path works unchanged. One bubble either way. A field focused before the content script ran (an autofocused user name) is reported when the script starts, or when the page gets the focus (a tab loaded in the background); the same focus is reported once. A report that comes after AT-SPI's focus still brings the bubble (the vault waits up to 3 s for it where AT-SPI tells no page); one that comes after the bubble still makes the fill a DOM fill when it is for the same kind of field on the same host. The vault's log names the add-on id of each extension that connects (the host passes it in its hello).
- Caught sign-ins give the vault's "Save login?" sheet (SV1); `[browser] save = true` in vault.toml (default); never-list `vault/browser-never.json` in the state dir.
- The theme module draws the toolbar icon from spectra-theming's `icons` target, sent by the host (`theme.rs` reads theming's file only).
- Install: home-manager `programs.spectra.vault.browser.enable` (the host manifest for Zen/Firefox), the add-on from `programs.spectra.vault.browser.extension` (the signed XPI from `signed/` for the version, else unsigned).
- History: decisions 115 (the extension and host, first slice; AMO signing later), 124 (the themed toolbar icon) ([shell: docs/decisions](https://github.com/spectra-org/shell/blob/master/docs/decisions)).

## Layout (one extension, one host, modules inside)
- `extension/`: the MV3 add-on (id `browser@spectra-org.github.io`).
  - `core/`: `link.js` (the native port to the host: opened on first use and
    again after a drop, `{module, type, …}` messages, the versioned hello),
    `background.js` (the module list; each module starts on the link).
  - `modules/vault/`: `background.js` (tab and frame from the browser, never
    the page; fills only into the active tab of the focused window),
    `steps.js` (two-page sign-ins), `content/` (`field.js` which inputs are
    login fields, `capture.js` what a submit holds, `main.js` the listeners
    and the fill). `modules/theme/`: the toolbar button's icon in
    Spectra's colours (124): the host sends the SVG spectra-theming's
    `icons` target rendered, `icon.js` draws it; without it, the packaged
    icon. It opens the link at start. A later feature is one more folder and one more line in
    `core/background.js`; nothing switches modules on or off.
- `crates/browser-host` (`spectra-browser-host`): started by the browser
  (stdio), framing, routing by module, the vault relay (raw lines to the
  vault socket as client `browser`), the themed icon (`theme.rs`, reads
  theming's file only). Kit only: it does not link vault-core
  (117).
- `nix/`: `package.nix` (the host, its manifest in
  `lib/mozilla/native-messaging-hosts/spectra_browser.json`, the unsigned
  XPI), `xpi.nix` (the add-on package for home-manager profiles; the signed
  XPI from `signed/` when there is one for the version), `home/`
  (`programs.spectra.vault.browser`).
- `signed/`: signed XPIs, one per version (from `tools/browser-ext/sign.sh`).
- `tests/`: node tests of the pure parts.
- `docs/protocol.md`: the extension ↔ host protocol (v1) and the vault messages.

## Rules the vault enforces (115)
- A password leaves the vault only for a fill you chose in the bubble (or
  the fill key's one clear match), for a login whose URIs match the field's
  frame origin (another login only after you said yes to the bubble's
  "Fill … on …?" for a pick from Other logins…), into the field that still
  has the focus (waited for up to 1.5 s when the bubble had the keyboard),
  in the browser
  whose window Hyprland has focused (the host's parent process). The
  extension checks again: active tab, focused window, same frame origin,
  same focused element.
- Nothing is saved without your click on the sheet. Not while the screen is
  shared (`[modes] sharing = "hidden"`), not for sites marked "Never", not
  what the vault already has. `[browser] save = false` turns the offer off.
- A `browser` client may only report fields and sign-ins: no list, search,
  reveal, quit.
- With the extension connected, the browser's window takes origin, field
  kind and the fill from it; without (no extension, Chromium, Electron) the
  AT-SPI autofill works as before. One bubble either way. Turn off the
  Bitwarden extension's own save prompt and inline menu, or you get two.

## Install (home-manager)
```nix
programs.spectra.vault.enable = true;
programs.spectra.vault.browser.enable = true;   # the host for zen-browser / firefox, else ~/.mozilla
programs.zen-browser.profiles.default.extensions.packages = [ config.programs.spectra.vault.browser.extension ];
```
Zen and release Firefox load only signed add-ons, so sign each version once
(below). The bubble's place still comes from AT-SPI: keep
`programs.spectra.vault.autofill.enable` on for Zen.

**Updates and Zen/Firefox:** the browser decides whether a profile add-on
changed by the xpi file's mtime alone (`XPIState.getModTime`, a plain
`stat`, symlinks followed; size is not compared), and every Nix store file has
mtime 1, so after a version bump the browser keeps the old add-on recorded in
`addonStartup.json.lz4`. Spectra's home-manager module therefore runs an
activation step (`programs.spectra.vault.browser.refreshProfiles`, on by default):
for each profile under `~/.config/zen`, `~/.zen` and `~/.mozilla/firefox`
whose `extensions/browser@spectra-org.github.io.xpi` now resolves to another store
path than at the last run (recorded in `$XDG_STATE_HOME/spectra/browser-xpi`),
it deletes that profile's `addonStartup.json.lz4` only. Nothing else
(`extensions.json`, other add-ons) is touched, and an unchanged xpi is a
no-op. Restart the browser after the switch; do it with the browser closed, as
a running one may write the file back. It works for any install route that
links the xpi into the profile. Other profile folders:
`programs.spectra.vault.browser.refreshProfiles.roots`.

## Signing (one-time setup, then once per version)
1. Sign in at https://addons.mozilla.org (a Firefox account) and open
   *Developer Hub → Tools → Manage API Keys*
   (https://addons.mozilla.org/developers/addon/api/key/). Generate
   credentials: a JWT issuer (`user:…`) and a JWT secret.
2. Keep them in your secret store, e.g. `AMO_KEY_COMMAND="pass show amo"`
   printing `<issuer> <secret>`, or export `WEB_EXT_API_KEY` /
   `WEB_EXT_API_SECRET` for one run. Never commit them.
3. Bump `version` in `extension/manifest.json`, then
   `nix develop -c tools/browser-ext/sign.sh`: `web-ext sign --channel
   unlisted` uploads it, AMO signs it automatically (minutes; unlisted
   add-ons are not reviewed or listed), and the signed XPI lands in
   `signed/spectra-browser-<version>.xpi`. Commit it; `nix build
   .#spectra-browser-xpi` then uses it.
The first upload creates the add-on on your account under the id
`browser@spectra-org.github.io`; keep the id (a new one is a new add-on).

## Develop and check
- `nix develop -c node --test browser/tests/*.test.mjs`
- `nix develop -c tools/browser-ext/test.sh`: headless Firefox (own HOME,
  profile, socket, D-Bus; no display) with the extension as a temporary
  add-on, the real host and a fake vault serving a login page: focus report,
  DOM fill, caught submit.
- Try it by hand: `web-ext run --source-dir browser/extension` (a
  throwaway profile) with the host manifest in `~/.mozilla/native-messaging-hosts`,
  or `about:debugging` → Load Temporary Add-on (gone on restart).

## Files

The folders are listed under Layout above. Besides them:
- `crates/browser-host/src/`: `main.rs`, `frame.rs` (stdio framing), `route.rs` (by module), `relay.rs` (to the vault socket), `theme.rs` (the icon).
- `tools/browser-ext/test.sh` (headless Firefox, fake vault), `tools/browser-ext/sign.sh` (AMO signing, the user's keys only).
- Vault side: `crates/vault-service/src/browser/` (session, fill, save, never-list, peer check); gallery page SaveLogin.
