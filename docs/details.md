# Spectra Vault: details

For contributors and for setups beyond the README: how it works now, the CLI, per-part setup and where the code is.

A Bitwarden-compatible password vault for Spectra (decision 105): your
Bitwarden or Vaultwarden accounts in the Passwords app, TOTP codes, copy with
auto-clear, typing (off by default) and an SSH agent. Optional and
self-contained, like [music](https://github.com/spectra-org/music) and [home](https://github.com/spectra-org/home).

- `crates/vault-core` (`spectra-vault-core`): the model (wire types), the
  config (`vault.toml`), the service protocol, paths and how to start the
  service. No crypto (the Spectra daemon could link it; it does not today).
- `crates/vault-service` (`spectra-vault`, binary `spectra-vault`): the
  service and CLI. Domain folders: `vault/` (accounts open or locked, items,
  search, the `VaultProvider` port and a fake), `bitwarden/` (the adapter:
  `bitwarden-crypto` 4.0.0 under its GPL-3.0 option for every key and field,
  our own HTTP; `check`: Test connection; `testkit` makes throwaway
  Vaultwarden accounts), `accounts/` (on the accounts kit `spectra-accounts`,
  106: port `AccountStore` (the kit's accounts.json + each account's
  keys.json), `roster` (config + app merged), `flow` (the Bitwarden sign-in
  behind the kit's `LoginFlow`), `migrate` (105's accounts.json, once)),
  `output/` (ports `Clipboard`, `Typer`, `FocusProbe`: wl-copy, wtype,
  hyprctl), `ssh/` (the agent: wire, keys, list/sign/session-bind), `lock`
  (idle, logind suspend), `service/` (socket, clients, operations, the SSH
  confirm gate), `cli/`, `totp`, `secret` (mlock'd, zeroed buffers), `fido/`
  (passkeys: the helper link, makeCredential and getAssertion through the
  sheets; see Passkeys).
- `crates/vault-fido` (`spectra-vault-fido`): the protocol side of a FIDO2
  authenticator (CTAPHID, CTAP2, credentials), no I/O.
- `crates/fido-helper` (`spectra-fido-helper`): the root service owning
  `/dev/uhid` (one virtual key per user), `nix/nixos/fido.nix`.
- `shell/`: the QML packages Spectra's shell links in: `modules/vault`
  (`VaultLink`, the shell's connection; `PasswordsApp`, the app window's
  link and the global spectra:passwords) and `designs/minimal/vault`
  (`VaultSshCard`). Spectra's side: `VaultHost` (sharing and lock hooks, the
  SSH question with `[ssh] ask = "shell"`). The Passwords app,
  `vault-app.qml` (see The Passwords app): `modules/vault` (`Passwords`, its
  data; `passwords.js`, the list logic; `keys.js`), `designs/minimal/
  VaultAppMain.qml`, `designs/minimal/vault/app/`. Also the vault's
  own sheets app, `vault-sheets.qml` (see Sheets): `modules/vault`
  (`SheetsLink`, its connection; `VaultAccounts`, the accounts page's
  provider; `sheets.js`), `designs/minimal/VaultSheetsMain.qml`,
  `designs/minimal/vault/sheets/` (one component per sheet and their
  pieces), `designs/minimal/vault/accounts/` (VA1, shown in the app), `VaultLook`; the QML kit ([`kit: qml`](https://github.com/spectra-org/kit/blob/master/qml)) by
  links (core, Look, blocks, motion, the accounts pages, AppWindow,
  modules/windows, fonts). The service starts it (`sheets_app`, port
  `SheetsApp`).
- `nix/`: the package (`nix build .#spectra-vault`).

## What it supports

| What | Supported | Not supported |
| --- | --- | --- |
| Servers | Bitwarden (US, EU), self-hosted Bitwarden or Vaultwarden, over https | SSO, Key Connector, API-key login |
| Second factor | TOTP, email code, new-device code | Duo, WebAuthn |
| Bubble at login fields | GTK 3/4, Qt 6, Firefox, Zen, Chromium and Electron apps, qutebrowser | terminals |
| Passkeys | any browser or app that takes a USB security key | phone (hybrid), PIN on the key, U2F |

Unlocking is local, also offline: master password, a PIN, or the keyring; optionally a finger (fprintd) after one unlock with the master password or PIN (`[unlock.fingerprint]`). The master password is never read from a file.


## How it works now

- One service per session, `spectra-vault serve`, holds every secret: accounts open or locked, items, search, writes to Bitwarden, TOTP, the clipboard and typing, the SSH agent, passkeys (with the root `spectra-fido-helper`), autofill. Socket `$XDG_RUNTIME_DIR/spectra-vault.sock` (or `<SPECTRA_SOCKET>-vault`), log in `vault/` in the state dir.
- Clients and what each may see: the Passwords app (`vault-app.qml`, client "app") and the sheets app (`vault-sheets.qml`, client "sheets", started by the service) are the only processes that get secrets; Spectra's shell (`VaultLink`, `VaultHost`) gets no secret; the browser host (client "browser", browser) may only report fields and sign-ins; the daemon ([`shell: crates/vault-client`](https://github.com/spectra-org/shell/blob/master/crates/vault-client), client "spectra") gets `hello`/`bye` only.
- The daemon starts the service at daemon start while the vault is on (installed unless the config sets `enable`; not with `SPECTRA_VAULT_AUTOSTART=0`) so the keyring unlock and the passkey key are there from login; the `spectra-vault` user unit is also wanted by graphical-session.target.
- Providers sit behind the `VaultProvider` port (`vault/`): the Bitwarden adapter (`bitwarden/`, `bitwarden-crypto` =4.0.0 under its GPL-3.0 option, own HTTP) and a fake. Output behind ports `Clipboard`, `Typer`, `FocusProbe` (wl-copy, wtype, hyprctl).
- Accounts live in the app (`vault/accounts.json` via the accounts kit; each account's keys in `vault/<name>/keys.json` beside its encrypted cache `sync.json`); the master password never sits in a file or behind a command; quick unlock by PIN or `[unlock] keyring`. Which accounts autofill offers in which app (by window class) is a per-account rule in `vault/scopes.json`.
- Config: `SPECTRA_VAULT_CONFIG`, else `vault.toml`, else `[vault]` in config.toml. Main keys: `[lock] idle_min = 15`, `[clipboard] clear_s = 30`, `[type]`, `[ssh]`, `[passkeys]`, `[autofill]` (off by default), `[fill]` (also `request`, apps' "Fill from vault"), `[browser] save`, `[window]`, `[modes] sharing`, `[session] signed_in_target`.
- Locks on `idle_min`, Spectra's lock and suspend. While sharing: names only, no reveal, history or writes.
- Apps ask to be filled (VS1 of 173): `fill_request {class, url}` opens the WL1 sheet for the server's host and, once confirmed, types user name, Tab, password into the asking window (its class matching `[fill] request_classes`, default `spectra` and `spectra-*`, its process the socket peer or the peer's parent); nothing goes back over the socket. Their add forms also say `fill_page {url}`: the form's server becomes the page of that process's window (its class matching `[fill] request_classes`), so the autofill bubble and the fill key offer its logins at the form's fields, as on a web page (`autofill/forms.rs`). The first unlock of a session starts `spectra-signed-in.target` (AS1, `[session] signed_in_target`; nothing without a systemd user manager).
- Fingerprint (decision 171, `[unlock.fingerprint] enable`, off by default): after an unlock with the master password or PIN the service keeps that account's user key in its own memory (`fingerprint/held.rs`: mlock'd, zeroed on drop; the process is not dumpable, so no core dump and no ptrace by other processes of the user). A lock keeps it; the unlock sheet (VK1) then opens on the finger (FV2): the service itself claims the reader over fprintd on the system bus (`Claim`, `VerifyStart("any")`, `VerifyStatus`, `VerifyStop`, `Release`; only the `verify` polkit action) and on a match opens the account from the held key. The key goes after `max_age_h` (boot clock), 3 failed fingers in a row, `spectra-vault lock --forget` (`lock` with `forget`), a sign-out, the option switched off, before a sleep when the machine can hibernate (logind does not say which sleep comes; the service holds a delay inhibitor so this happens first) or every sleep with `forget_on_suspend`, and with the service (a restart needs the master password or PIN once: the sheet says so). The autofill bubble's inline unlock takes a finger too (the reader runs only while the bubble shows; a match opens the account and the logins follow). With `[passkeys] verify = "always"` a finger also verifies a passkey sign-in (PK1) or a new passkey (PN1) for an account whose key is held. The security key's PIN (TW1) never takes one: CTAP's clientPIN compares a hash of the PIN the host typed with a secret, which a finger is not; its unlock sheet is typed only (a finger unlock there left no secret to compare with). A keyring unlock keeps nothing.
- Updates: a changed unit restarts once on `home-manager switch`; an app window of another build quits when the new one is opened (108).
- History: decisions 173 (fill requests, the signed-in target), 105 (the vault, rounds 1-3: Passwords app, passkeys, autofill), 106 (accounts kit), 111 (keyring never prompts on a read), 114 (which accounts autofill offers in each app), 115 (the browser extension as a sensor), 121 (the fill key's hint). The launcher's vault mode of 105 round 1 was replaced by the Passwords app (round 3) ([shell: docs/decisions](https://github.com/spectra-org/shell/blob/master/docs/decisions)).

## Use

```
spectra-vault login https://vault.example.org you@example.org [--name work]
                       # asks for the master password, then a 2FA code if needed
spectra-vault status | list [search] | sync | lock [name] | unlock [name] [--pin]
spectra-vault pin set|clear <name>   # quick unlock with a PIN
spectra-vault login <name>           # sign in an account vault.toml declares
spectra-vault accounts | logout <name> | quit
spectra-vault accounts open          # the Passwords app on its accounts page
spectra-vault app [open|toggle|close|quit]   # the Passwords app
spectra-vault ssh-socket             # the agent's socket, for SSH_AUTH_SOCK
```

## The Passwords app

`spectra-vault app [open|toggle|close|quit]`, the launcher entry "Spectra
Passwords", or Spectra's global `spectra:passwords` (bind it yourself, e.g.
`hl.bind("SUPER + P", (hl.dsp.global("spectra:passwords")))`; also `qs ipc
call passwords toggle`). Its own Quickshell process like music and calendar
(`qs -p shell/vault-app.qml`, app id and class `spectra-vault`,
title "Spectra Passwords", IPC target `vaultapp`, log `vault/app.log`); it
starts the service when none answers. Mockup
[`shell: docs/designs/mockups/Passwords.dc.html`](https://github.com/spectra-org/shell/blob/master/docs/designs/mockups/Passwords.dc.html) (105 round 3, picked PA1 + PD1):

- PA1: the sidebar (New login, a new note; All items, Passwords, Passkeys,
  Codes, Cards, Notes, Identities, SSH keys, Security, Deleted, with counts;
  the accounts (a lock while locked) and folders / collections; Accounts at
  the foot), the list (a line per locked account with Unlock: the vault's
  own VK1 sheet), the detail.
- PD1: user name, password (dots; Show for 20 s, then hidden), the live code
  with its ring, passkeys, the websites and apps it fills on with their
  match rule, notes (Show), the password history (the earlier ones on
  demand), dates. Edit turns the pane into fields (Cancel / Done,
  Ctrl+Enter saves); the dice open the generator (words from the EFF list,
  characters or a PIN, made in the service). Delete moves to Deleted
  (Bitwarden's trash); there Restore and Delete for good.
- Security: reused (the same password on two live logins of the open
  accounts) and weak (a local estimate under 50 bits) are worked out in the
  service; breached passwords (Have I Been Pwned) are later and opt-in.
- Writes go to Bitwarden as the official clients do: the cipher as synced
  with only the changed fields encrypted anew (item key kept), the old
  password into `passwordHistory`, `lastKnownRevisionDate` checked (changed
  elsewhere: synced, try again); new logins and notes under the user key;
  then a sync.
- The accounts page (106 kit; was the sheets app's VA1 window) is in the
  app: Accounts at the sidebar foot, `spectra-vault accounts open`, and the
  app opens on it while there is no account.
- Keys (`?`): ↑/↓ or j/k, / or Ctrl+F search, c copy the password, u the
  user name, t the code, r show, e or Enter edit, f favourite, Delete,
  Ctrl+N new login, Ctrl+B sidebar, Ctrl+S sync, Ctrl+L lock all; Esc
  closes the sheet, editor, accounts page, search, then the selection.
  Tests: `nix develop -c tools/vault-keys-test/run.sh`.
- `[window] window = "float" | "tile" | "rules"`, `close = "hide" | "quit"`, `decorations = "auto" | "app" | "system" | "none"` (the window's own minimize, maximize and close in the header on a floating desktop; none on a tiling one)
  (as music and calendar; it reopens as left per monitor:
  `vault/window.json`).
- While sharing (010, `[modes] sharing = "hidden"`): names only; no Show,
  history or writes.

Gallery: `spectra-org/shell/tools/gallery/render.sh <out> all Passwords,PasswordsEdit,PasswordsSecurity,PasswordsNew,PasswordsSharing`.

The launcher's vault mode (`*`, `>vault`) was removed (105 round 3); a
`[launcher]` table in vault.toml is left out with a warning.

## Sheets

Questions that take a secret or a decision are asked by the vault itself,
in its own small Quickshell process, the sheets app (`qs -p
shell/vault-sheets.qml`; in the package
`share/spectra-vault/shell`). The service starts it when it has a question
(log `sheets.log` in the vault state dir); it puts one sheet at a time over
a scrim on the focused monitor (layer namespace `spectra-vault-sheet`, the
keyboard while it shows; Enter the blue button, Esc cancels; others wait in
line) and quits by itself: 30 s after the last sheet, at once after one a
secret was typed in. A sheet still unanswered when it quits (the bubble for
the field still focused right after an unlock in it) goes to the app the
service starts next. Mockup [`shell: docs/designs/mockups/VaultSheets.dc.html`](https://github.com/spectra-org/shell/blob/master/docs/designs/mockups/VaultSheets.dc.html):

- VK1 unlock: the account's avatar, name and server, who asks, the PIN
  (six boxes wide; a longer PIN scrolls to its newest boxes; opens on it when one is set) or the master password ("Use master
  password" or Tab switches), the last try's error (the sheet shakes).
- PK1 passkey sign-in: the site's passkeys (↑/↓, Enter continues), the PIN
  or master password inline with `[passkeys] verify = "always"`, "no
  passkey" when none matches.
- PN1 save a passkey: a section per account with its logins for the site
  and a New login.
- WL1 which login (`spectra-vault fill`): the logins, Type (with `[type]
  enable`, Enter) / Copy password (Shift+Enter) / Copy code (Ctrl+Enter),
  Ctrl+U the user name.
- SS1 SSH (`[ssh] ask = "sheet"`, the default): the key, account,
  fingerprint, program, host key, a 30 s ring; Allow once (Enter), Allow for
  this session (Shift+Enter: until the vault locks), Deny (Esc). `ask =
  "shell"` keeps the older VS1 card in Spectra's shell.
- VA1 the accounts page (in the Passwords app since round 3; `spectra-vault accounts open`): the accounts
  kit's page (unlocked, locked, sign-in needed), the detail (Sync now,
  Lock / Unlock, the PIN switch: set or clear a PIN, typed here; Sign out,
  Remove) and the add steps (Server, Sign in, Verify, Done).

Gallery: `spectra-org/shell/tools/gallery/render.sh <out> all VaultSheets,VaultAccounts`.

Config (`~/.config/spectra/vault.toml`, or `[vault]` in config.toml):

```toml
[window]
window = "float"      # the Passwords app: "tile" | "rules"
close = "hide"        # "quit"
[clipboard]
clear_s = 30          # 0: never
[type]
enable = false        # typing into the focused window
delay_ms = 300        # then the window must still be the one asked for
enter = false         # Enter after the password
[lock]
idle_min = 15         # 0: never
on_screen_lock = true
on_suspend = true
[unlock]
keyring = false       # keep the user key in the session keyring; opens every account at service start (waits, without a prompt, until the login keyring is unlocked)
[unlock.fingerprint]
enable = false        # a finger (fprintd) unlocks an account opened with its master password or PIN since the service started; also the autofill bubble's unlock, and passkey sign-ins and saves with verify = "always"
max_age_h = 24        # 1-168: the held key goes after this long (suspended time counts)
forget_on_suspend = false  # also forget before every suspend (a machine that can hibernate always forgets before a sleep)
[ssh]
enable = false
confirm = "always"    # "session" | "never"
ask = "sheet"         # SS1 in the vault's sheet | "shell": VS1 in Spectra's shell
[modes]
sharing = "hidden"    # "shown"
[sync]
refresh_min = 30
```

The SSH agent never sets `SSH_AUTH_SOCK`; with home-manager:
`home.sessionVariables.SSH_AUTH_SOCK = "$XDG_RUNTIME_DIR/spectra-vault/ssh-agent.sock";`
(it then replaces gpg-agent's or gnome-keyring's agent).

## Accounts

Accounts live in the app (106, the accounts kit): `vault/accounts.json` in
the state dir holds the ones added here (name, server, email; no keys), and
each signed-in account's keys (the user key wrapped by the master key, KDF,
private key, refresh token and PIN wraps, device id) are in
`vault/<name>/keys.json` beside its encrypted cache `sync.json` (0600). A
phase 1 `accounts.json` is moved over once and kept as
`accounts.json.pre106`.

Signing in is a server round trip that makes the account: server
(`bitwarden.com`, `bitwarden.eu` or your address) → email and master
password → a second factor when the server wants one (authenticator code;
an emailed code, sent again on request; bitwarden.com's new-device code) →
the account is kept and unlocked. Unlocking afterwards is local (master
password, PIN or keyring) and never asks the server. `spectra-vault login`
runs it on the terminal; the accounts window (`spectra-vault accounts
open`) runs it in the vault's own sheets app, never in the shell: the service takes the master password and
codes only from the sheets app or the CLI.

Accounts may also be declared, read-only in the app ("managed by
vault.toml") and "Sign in needed" until you sign in once
(`spectra-vault login work`):

```toml
[[accounts]]
name = "work"
server = "bitwarden.eu"   # bitwarden.com | bitwarden.eu | https://vault.example.org
email = "me@example.org"
```

There is no `password_file` or `password_command` for the vault (a config
error): the master password opens every key, so it never sits in a file or
behind a command; use a PIN or `[unlock] keyring` for quick unlocks.
`spectra-vault accounts` lists them; `logout <name>` removes an account
added here and signs a declared one out (it stays listed).

## Passkeys

The vault's Bitwarden passkeys (`login.fido2Credentials`) work outside
the browser extension as a virtual FIDO2 security key (105 phase 3): a
small root service, `spectra-fido-helper`, owns `/dev/uhid` and gives you
one virtual USB key; `spectra-vault serve` answers it (CTAP2 over HID).
Browsers, libfido2 and apps built on it see a security key. Signing in asks
in the vault's passkey sheet (pick the passkey, Continue); a locked vault
asks for an unlock first. A new passkey goes onto the site's login (one per
login, as Bitwarden keeps it) or a new login, and is saved to the server
before the site gets it. Counters stay 0 (Bitwarden's way) unless the
passkey already counts. Packed self-attestation (no certificate), our own
AAGUID.

NixOS (the helper; only these users reach its socket):

```nix
imports = [ spectra.nixosModules.default ];   # 107
programs.spectra = { users = [ "alice" ]; vault.passkeys.enable = true; };
# or, as before: imports = [ spectra.nixosModules.spectra-vault-fido ];
#                services.spectra-vault-fido = { enable = true; users = [ "alice" ]; };
```

home-manager (107, 143): `programs.spectra.vault = { enable = true; passkeys.enable = true; settings = { … }; }`
(`passkeys.enable` writes `[passkeys] enable = true`; `settings` is typed
from the Rust config, written to `~/.config/spectra/vault.toml`;
`extraSettings` raw; every key in [shell: docs/options.md](https://github.com/spectra-org/shell/blob/master/docs/options.md)) and, with
`programs.spectra.advanced.services.manage` (default), a `spectra-vault` user unit
started on use. The browser extension's host is `programs.spectra.vault.browser`
(browser).

`vault.toml`:

```toml
[passkeys]
enable = true
verify = "unlock"     # "always": the PIN or master password in the sheet each time
socket = "/run/spectra-fido/helper.sock"
```

The service connects to the helper (retrying every 5 s while it is
missing) and the key appears; turning it off removes it.

- Browsers: in the passkey dialog pick "security key" (USB), not "this
  device" or a phone.
- teams-for-linux (2.10 or newer): `~/.config/teams-for-linux/config.json`
  `{ "auth": { "webauthn": { "enabled": true } } }`; it needs libfido2's
  `fido2-tools` on PATH (nixpkgs `libfido2`). Microsoft/Entra must accept a
  security key (or the passkey already in the vault): an admin can limit
  keys by AAGUID.
- Not supported: CTAP PIN, hmac-secret/credBlob and other extensions,
  hybrid (phone) sign-in, U2F/CTAP1.

## Autofill (AF1)

105 round 3, mockup `Passwords.dc.html` AF1: the vault follows the keyboard
focus on the accessibility bus (`autofill/atspi/watch.rs`: registers
`object:state-changed:focused`; per focus the role, states, a password field
nearby, the page host, the field's extents and the app's pid; never a
field's text or a title; a one-line field's name, description and
attributes only to tell a one-time-code field, reduced to yes/no). A login
field (`password text`; a one-line field with a password nearby; right
after a fill on that page, a one-line field: the code step) of the focused
Hyprland window gets the bubble under it: the `autofill` sheet, drawn by
the sheets app as a non-modal layer surface (`spectra-vault-autofill`)
without the keyboard. Its logins come from the open accounts only (the page
by each URI's own Bitwarden match rule, else `[autofill] match`, default
`host`; without a login for the host, the site's own (bare site or sign-in
host, single sign-on); no page: `app://<class>` or the class; no fallback),
at most 5, the rest under Other logins…; no login of its own on a field
that is surely a login field in its page (the extension's field of the top
page, or a password field): "Other logins…" alone (`others`, default on;
the search, a pick asked first, so a login saved for `ldap.<site>` fills
`auth.<site>`); each locked account (only those the app may see, 114) is a quiet
"Unlock <name>…" row (its PIN or master password inline), so one open
account is enough; the only account locked: the unlock inline at once. A
click types (wtype, the window re-checked before every part): user name,
Tab, password from the user name field; the password from a password field;
the code. A passkey for the site: a hint row (the page's own button starts
it, then PK1). Other logins… opens in place (every match, then "Search all
logins…" over every login, with the keyboard; a pick not for the page asks
first: "Fill the <its host> login on <page>?", Fill (Enter), Fill and
remember (adds the page to its URIs, written to the server), Cancel),
Passwords the app. After an
answer (a fill, Esc) the bubble stays closed for that window and page until
the focus moves to another field (the vault's own typing, and the field's return when the keyboard comes back from the bubble, never reopen it). A pick types once the field has the focus again (up to 1.5 s); else nothing, and the log says what had the focus (another object of the app, another app, nothing) and what the field said.
It follows its window: hidden when another window has the focus (workspace
or monitor switch; Hyprland's event socket, names only), back with it,
moved along when the window moves; gone when another layer opens (the
launcher; `openlayer`) or when it had the keyboard and lost it. An account
unlocked elsewhere (the app, the keyring at login) brings the bubble to the
field that still has the focus. A field focused before it could be offered
(an autofocused field whose page still lays out and has no size yet, or
the extension's report still to come) is tried again for 3 s while it
keeps the focus: its size asked every 200 ms, and at each report; no
refocus needed. In a browser with the extension (115) its
report decides; when it says nothing for a field AT-SPI calls a login
field inside a page (its script not there: an older add-on, a page loaded
before it), AT-SPI's field stands; a report of the same kind and host that
arrives by the pick (late: the page was idle, the window got the keyboard
back) still fills by DOM, else typed; the address bar gets nothing. The
log names each extension that connects (its add-on id; an old 0.1.x one
is called out).

`spectra:passwords_fill` (like Bitwarden's Ctrl+Shift+L): on a login field
it fills the one clearly best login at once (no bubble); a tie or a locked
vault opens the bubble with the keyboard (↑/↓, Enter, Esc); no login for the field
but others to search: the search at once; on a code field
it types the code; when the app's focus moved on to something that made no bubble (a field the extension did not report, another tab) it treats that like no login field; without a login field it opens WL1 below when the
window has a login of its own (`app://<class>`), else `fallback` decides:
`none` (default) does nothing visible, `hint` shows "No login field here",
`picker` opens WL1 over every
login (type to search), `passwords` opens the Passwords app with its search.
Spectra binds no key for it: bind one yourself, e.g.
`hl.bind("SUPER + SHIFT + P", hl.dsp.global("spectra:passwords_fill"), { description = "spectra:passwords_fill" })`:
the bubble shows that key (read with `hyprctl -j binds` at start and on
every config reload, 121; Hyprland's Lua binds report no global name, so
the description is how it is found). `hint_key` overrides it; `""` hides it. After a fill of a login with a
TOTP (from the bubble, the fill key or the Fill sheet), `totp` decides the code: `auto` copies it right after the login
and types it into the next code field of the same page (by its name: otp,
code, 2fa, verification, one-time-code…; another one-line field gets
nothing, the fill key types it there), `bubble` offers it there,
`clipboard` only copies it, `off`. The Fill sheet's unlock (a locked vault)
is for the first account the app may see (114).

```toml
[autofill]
enable = true          # the bubble at login fields
show = "focus"         # "key": only on spectra:passwords_fill
accessibility = true   # turn org.a11y.Status IsEnabled on while autofill is on
code_s = 120           # the code step after a fill (0: never)
match = "host"         # URIs without their own rule: domain|host|starts_with|exact|regex|never
# hint_key = "SUPER SHIFT P"  # unset: the key bound to spectra:passwords_fill in Hyprland; "" hides the hint
submit = false         # Enter after the password
totp = "auto"          # the code after a fill: auto|bubble|clipboard|off
fallback = "none"      # the fill key with no field and no login: none|hint|picker|passwords
others = true          # "Other logins…" (the search) on a login field without a match
suggest_after = 3      # fills from one account in an app before "Only <it> here?" (0: never)
suggest = "app"        # where it asks: app (the account page) | bubble (once, in the bubble)
```

Which accounts an app sees (114): with no rule every app sees every
account. Each account's page in the Passwords app has "Use in apps": a
switch per app (by window class; every app filled into is listed, others
can be added) and "Other apps". The rules live in
`~/.local/state/spectra/vault/scopes.json`, never in vault.toml; the CLI:
`spectra-vault apps [<account> <class>|others on|off | forget <class>]`.
After `suggest_after` fills from one account in an app (none from another),
the account's page asks "Use only <account> there?" until answered
(`suggest = "bubble"`: once, in the next bubble there). A browser profile
needs its own class to be told apart, e.g. Zen started with
`--name zen-work` (and `StartupWMClass=zen-work` in its desktop entry).

Apps read `IsEnabled` when they start; the bus launcher keeps it in dconf
(`org.gnome.desktop.interface toolkit-accessibility`), so after the first
time it is on from login on. Apps already running when it first turns on
need a restart (private-bus checks: `atspi.sh chromium-late`, Chromium
without `--force-renderer-accessibility`, shows no field before or after
the switch; `firefox-late` exposes its tree after it, a focused object but
not yet the password field the page focused before; turning it off and on
again is no cure). Electron apps also want `--force-renderer-accessibility` (vesktop,
teams-for-linux), Firefox / Zen `GNOME_ACCESSIBILITY=1` (the user's probe,
2026-11-24); terminals expose nothing. At a session's start the vault
retries the switch and the accessibility bus (backing off to 5 s) and
registers again when the registry (re)starts; each cause is logged once.
Tests: `autofill/bubble_tests.rs`, `locked_tests.rs`, `key_tests.rs`,
`follow_tests.rs` (fakes), `atspi/startup_tests.rs` (a private
dbus-daemon that comes late), the bubble's row handlers off-screen:
`nix develop -c tools/vault-bubble-test/run.sh`, the watcher against a GTK3
window on a private accessibility bus: `nix develop -c
tools/vault-test/atspi.sh gtk3`; the bubble's search round typed in Firefox or Zen without the extension: `atspi.sh firefox-bubble` (`FIREFOX=<zen-beta-bin-unwrapped>/bin/zen-beta` for Zen's engine, `STANDIN=qt` for a Qt stand-in). Gallery: `AutofillBubble`.
Every bubble and fill decision is one line in the journal
(`vault: autofill: …`): the class, the field kind, page or not, what the
bubble offered or why there was none (the accounts open, locked and kept
out there), what the fill key did, how a fill and its code went; never a
host, address, user name or title. `SPECTRA_VAULT_DEBUG=1` (or `SPECTRA_VAULT_FILL_DEBUG=1`) logs each focus
(role, near, host known or not, extents) and every retry.


## Fill

A hotkey fills a login into the focused app (macOS-style): the vault reads
the focused window from Hyprland (address, class, pid; never the title),
asks the accessibility bus (AT-SPI) whether a password field has the focus
and, in a browser, the page's host, then shows the WL1 sheet with the
matching logins (page host first, then the same site; without a host the
window class as in the launcher; nothing matches: every login). Enter types
(`[type] enable = true`; the window must still have the focus after
`delay_ms`): into a password field the password alone, else user name, Tab,
password. Without typing it copies the password; the sheet also copies the
user name or the TOTP code. Locked: the unlock sheet comes first.

```lua
hl.bind("SUPER + SHIFT + P", (hl.dsp.global("spectra:vault_fill")))
-- or without the shell: hl.bind("SUPER + SHIFT + P", (hl.dsp.exec_cmd("spectra-vault fill")))
```

```toml
[fill]
enable = true
atspi = true          # false: never ask the accessibility bus (class match only)
```

What AT-SPI tells (checked on a private Xvfb and a11y bus,
`tools/vault-test/atspi.sh`, 2026-11-23):

| App | Password field | Page host | Needs |
|---|---|---|---|
| GTK3 | yes (`password text`) | n/a | the a11y bridge (not `NO_AT_BRIDGE=1`) |
| GTK4 | yes | n/a | not `GTK_A11Y=none`; no Collection: a short walk |
| Qt 6 (Quick) | yes | n/a | a11y bus `IsEnabled`, or `QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1` |
| Firefox 158 | yes | yes (`DocURL`) | `GNOME_ACCESSIBILITY=1` or a screen-reader flag on the bus |
| Chromium 155 | yes | yes (`URI`) | `--force-renderer-accessibility` (else no web content at all) |
| Electron 43 | yes | yes (`URI`) | the same switch (on the app's command line) |
| qutebrowser 3.7 (QtWebEngine 6.11, 6.14) | yes | no (Qt's bridge has no Document interface); the origin from the vault's hook (`hooks/qutebrowser.py`, `programs.spectra.vault.autofill.qutebrowser`), which also fills by the DOM | `QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1`; without the hook the bubble offers "Other logins…" (search) unless a login matches the class |

Each probe answers in 3-15 ms (budget 150 ms, then "unknown" and the class
match). On NixOS, `services.gnome.at-spi2-core.enable = false` (the default
without GNOME) exports `GTK_A11Y=none` and `NO_AT_BRIDGE=1`: GTK apps then
expose nothing and the a11y bus is not started. `services.gnome.at-spi2-core.enable = true;`
turns it on; any app of the same user can read the bus (window contents),
and Chromium and Electron get slower with accessibility forced on. Without
it, Fill still works by window class. Debug: `SPECTRA_VAULT_FILL_DEBUG=1`
in the service's environment logs the field kind and whether a host was
found (never the host or any text).


### Fill from vault (an app asks, VS1)

An app's sign-in form (Music, Calendar, Home: the kit's "Fill from vault"
button) sends `fill_request {class, url}` over the vault socket. The vault
checks the asker, then runs the same Fill for the app's window with the
server's host as its page: the WL1 sheet "Fill for Music", searched for the
host when a login matches (Search all, or Esc, clears it), and on Enter
("Fill") user name, Tab, password typed into that window, never Enter, also
with `[type] enable` off (the button and the sheet are the consent). No
secret goes back over the socket; the app gets `done` or `failed` only.
Locked: the unlock sheet comes first. Refused: a class not in
`request_classes` (a class, or a prefix ending in `*`; Spectra's apps each
have their own, `spectra-calendar`, `spectra-music`, …: `//@ pragma AppId`),
a window class that is not the focused window's, an
asker that is not the focused window's process or its child (`SO_PEERCRED`),
a second request while one is open, a request less than 2 s after the last.
The app should put the focus in its user name field before it sends.

```toml
[fill]
request = true                               # apps' "Fill from vault" buttons
request_classes = ["spectra", "spectra-*"]   # the shell; every Spectra app (`*`: a prefix)
```

## Signed in (AS1)

On the first unlock of a session (master password, PIN, keyring or finger)
the service runs `systemctl --user start --no-block spectra-signed-in.target`
once, so apps `WantedBy` that target start after you've signed in. Behind
the `SessionTarget` port (`session/`; tests use a fake); nothing happens
without a systemd user manager (no `$XDG_RUNTIME_DIR/systemd/private` or no
`/run/systemd/system`, e.g. in tools/sandbox). The target itself ships with
the Spectra shell's home-manager module (the daemon and the welcome start it
too); without it the start fails once in the log and nothing else changes.

```toml
[session]
signed_in_target = true
```
The browser extension's "unlock with the desktop app" (native messaging
`com.8bit.bitwarden`) is not served: it is an internal protocol (a stdio
proxy, an RSA-wrapped session key, `UnlockWithBiometricsForUser` returning
the user key to the browser), several hundred lines plus manifests per
browser, and it only unlocks the extension; Bitwarden's protocol has no
fill or credential commands, so it would not add fill.

## Tests

`cargo test -p spectra-vault` (fakes), `nix develop -c tools/vault-test/run.sh`
(also against a throwaway Vaultwarden on 127.0.0.1: two accounts, item keys,
SSH keys, notes, offline unlock, refresh, PIN, keyring key, 2FA). Never a real
Bitwarden account, keyring or SSH agent. Passkeys:
`nix build .#checks.x86_64-linux.vault-fido-helper -L` (the helper) and
`nix build .#checks.x86_64-linux.vault-passkeys -L` (Vaultwarden, the helper,
the service and libfido2's fido2-cred/fido2-assert in a VM); uhid is never
used outside a VM. Fill: `nix develop -c tools/vault-test/atspi.sh [gtk3 gtk4 qt
chromium firefox electron]` (the AT-SPI adapter against throwaway login
forms on a private Xvfb, session bus and a11y bus).

## Files

- `crates/vault-core/`: model, config, protocol, paths, launch (thin wrappers over `spectra-servicekit`; no crypto).
- `crates/vault-service/`: `vault/` (domain, search, `VaultProvider`, fake), `bitwarden/` (adapter, `check`, `testkit`), `accounts/`, `scopes/` (per-app account rules), `autofill/` (AT-SPI watch, matching, the bubble), `browser/` (the extension's client role), `fido/`, `output/`, `ssh/`, `lock.rs`, `service/`, `cli/`, `sheets_app.rs`, `generator.rs`, `totp.rs`, `secret.rs`.
- `crates/vault-fido/` (CTAPHID + CTAP2, pure), `crates/fido-helper/` (root uhid helper).
- `shell/vault-app.qml` (the Passwords app), `shell/vault-sheets.qml` (the sheets app), `shell/modules/vault/`, `shell/designs/minimal/vault/` (`app/`, `sheets/`, `accounts/`), `shell/designs/minimal/VaultAppMain.qml`, `VaultSheetsMain.qml`.
- `hooks/qutebrowser.py`: the qutebrowser fill hook. `nix/`: the package, `fido-helper.nix`, the icon, `home/` (home-manager: the app, `autostart.nix`, `autofill.nix`, `passkeys.nix`), `nixos/` (`autofill.nix`, `passkeys.nix`, `fido.nix` the helper service).
- Spectra side: [`shell: crates/vault-client`](https://github.com/spectra-org/shell/blob/master/crates/vault-client) (the daemon's client), [`shell: shell/designs/minimal/VaultHost.qml`](https://github.com/spectra-org/shell/blob/master/shell/designs/minimal/VaultHost.qml), `PasswordsApp` (spectra:passwords).
- Probes: `tools/vault-test/` (`run.sh`: throwaway Vaultwarden; `atspi.sh`), `tools/vault-keys-test/`, `tools/vault-bubble-test/`; NixOS VM checks `vault-fido-helper`, `vault-passkeys`; gallery pages VaultSheets, VaultAccounts, Passwords, PasswordsEdit, PasswordsSecurity, PasswordsNew, PasswordsSharing, AutofillBubble.
