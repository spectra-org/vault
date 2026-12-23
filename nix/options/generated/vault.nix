# Generated from Spectra's Rust config types (107). Do not edit by hand:
# run spectra-org/shell/tools/nix-options/gen (the test spectra-org/shell/crates/spectra/tests/nix_options.rs
# fails while this file and the Rust types differ).
{ lib, o }:
let
  t = lib.types;
  d.AccountEntry = t.submodule { options = {
    email = o.req { type = t.str; description = "The account's email."; };
    name = o.req { type = t.str; description = "The account's name in the app (letters, digits, - _ ., up to 40)."; };
    server = o.req { type = t.str; description = "`bitwarden.com`, `bitwarden.eu` or a self-hosted address."; };
  }; };
  d.Autofill = t.submodule { options = {
    accessibility = o.opt { type = t.bool; description = "Turn the session's accessibility on (`org.a11y.Status IsEnabled`)\nwhile autofill is on, so apps expose their fields without a screen\nreader; set back when autofill is turned off. Apps read it at their\nstart."; rust = true; };
    code_s = o.opt { type = (t.ints.between 0 600); description = "After a fill, offer the item's code on the next short field of the\nsame window for this long (seconds; 0: never)."; rust = 120; };
    enable = o.opt { type = t.bool; description = "Autofill at the focused field. Off by default: it needs the\nsession's accessibility on (every app then exposes its fields).\nOff, nothing of it runs: no accessibility listener, the switch is\nnever turned on, no bubble."; rust = false; };
    fallback = o.opt { type = d.Fallback; description = "The fill key where the focused window has no login field and no\nlogin of its own: nothing, a short hint, the picker over every\nlogin, or the Passwords app with its search.\n\n- `none`: Nothing visible.\n- `hint`: A short \"No login field here\" and nothing else.\n- `picker`: The \"Fill a login in <app>\" picker over every login (WL1).\n- `passwords`: The Passwords app, its search focused."; rust = "none"; };
    hint_key = o.opt { type = t.str; description = "The key shown on the bubble's first row. Unset: the key bound to\n`spectra:passwords_fill`, read from Hyprland (a Lua bind needs\n`description = \"spectra:passwords_fill\"` in its options). A value\n(e.g. \"SUPER SHIFT P\") overrides it; \"\" shows none."; rust = null; };
    match = o.opt { type = d.Match; description = "How a login's URI matches the page when the URI has no rule of its\nown (Bitwarden's \"default\"). `host`, not Bitwarden's `domain`, so\none site's many subdomains don't all match each other.\n\n- `domain`: The same site (base domain): every `*.example.org` login.\n- `host`: The same host (`auth.example.org`); another port or path ranks lower.\n- `starts_with`: The page's address starts with the URI.\n- `exact`: The page's address is the URI.\n- `regex`: The URI is a regular expression for the page's address.\n- `never`: Never offered."; rust = "host"; };
    others = o.opt { type = t.bool; description = "A login field with no login for its page or app still gets the\nbubble with \"Other logins…\" (the search over every login this app\nmay see, a pick for another site asked first), and the fill key\nthere opens that search. False: no bubble without a match."; rust = true; };
    show = o.opt { type = d.Show; description = "When the bubble shows.\n\n- `focus`: On every login field that gets the focus.\n- `key`: Only on `spectra:passwords_fill` (the key)."; rust = "focus"; };
    submit = o.opt { type = t.bool; description = "Press Enter after the password is filled."; rust = false; };
    suggest = o.opt { type = d.Suggest; description = "Where that suggestion shows: a banner on the account's page in the\nPasswords app until answered (`app`), or once as a line in the next\nbubble in that app (`bubble`).\n\n- `app`: A banner on the account's page in the Passwords app.\n- `bubble`: A line in the next autofill bubble in that app, once."; rust = "app"; };
    suggest_after = o.opt { type = (t.ints.between 0 100); description = "After this many fills from one account in an app (and none from\nanother there), suggest \"Only <account> there?\" (114). 0: never."; rust = 3; };
    totp = o.opt { type = d.Totp; description = "The item's code after a fill: typed into the next code field by\nitself (`auto`), offered there in the bubble, copied, or not at all.\n\n- `auto`: Copied right after the fill (for a code page the vault does not see) and typed into the next code field of the same page by itself.\n- `bubble`: Offered in the bubble on the next code field.\n- `clipboard`: Copied right after the login is filled (as Bitwarden does).\n- `off`: Not offered."; rust = "auto"; };
    trigger = o.opt { type = d.Trigger; description = "What starts it: the focus (`focus`, the bubble) or only the fill\nkey (`key`: no listener at all).\n\n- `focus`: The vault follows the keyboard focus on the accessibility bus and offers logins at a login field (the bubble).\n- `key`: Nothing is watched: the focused field is asked for only when `spectra:passwords_fill` is pressed (the picker then)."; rust = "focus"; };
  }; };
  d.Browser = t.submodule { options = {
    save = o.opt { type = t.bool; description = "Offer \"Save login?\" / \"Update password?\" after a sign-in the\nextension saw (nothing is saved without your click)."; rust = true; };
  }; };
  d.Clipboard = t.submodule { options = {
    clear_s = o.opt { type = (t.ints.between 0 600); description = "Seconds until a copied secret is cleared (if still ours); 0 never."; rust = 30; };
  }; };
  d.Close = t.enum [ "hide" "quit" ];
  d.Confirm = t.enum [ "always" "session" "never" ];
  d.Decorations = t.enum [ "auto" "app" "system" "none" ];
  d.Fallback = t.enum [ "none" "hint" "picker" "passwords" ];
  d.Fill = t.submodule { options = {
    atspi = o.opt { type = t.bool; description = "Ask the accessibility bus (AT-SPI) about the focused field."; rust = true; };
    enable = o.opt { type = t.bool; description = "The Fill hotkey (`spectra:vault_fill`)."; rust = true; };
    request = o.opt { type = t.bool; description = "Apps' \"Fill from vault\" buttons (`fill_request`): the vault's sheet\nopens for the app's server and types user name, Tab, password into\nthe app's window once you confirm (also with `[type] enable` off)."; rust = true; };
    request_classes = o.opt { type = (t.listOf t.str); description = "The window classes whose apps may ask (any case); one ending in `*`\nis a prefix. `spectra-*`: each Spectra app's own class (its\n`//@ pragma AppId`, e.g. `spectra-calendar`); `spectra`: the shell's\nwindows. The asker must also be the focused window's process, and\nyou confirm in the sheet."; rust = [ "spectra" "spectra-*" ]; };
  }; };
  d.Fingerprint = t.submodule { options = {
    enable = o.opt { type = t.bool; description = "A finger unlocks (also in the autofill bubble) and verifies passkey sign-ins and saves with `[passkeys] verify = \"always\"`."; rust = false; };
    forget_on_suspend = o.opt { type = t.bool; description = "Forget the held keys before every suspend too, not only before a\nhibernate (a machine that can hibernate always forgets them: logind\ndoes not say which sleep comes)."; rust = false; };
    max_age_h = o.opt { type = (t.ints.between 1 168); description = "Hours a held key lasts after the unlock that kept it (suspended time counts)."; rust = 24; };
  }; };
  d.Lock = t.submodule { options = {
    idle_min = o.opt { type = (t.ints.between 0 1440); description = "Minutes without use until every account locks; 0 never."; rust = 15; };
    on_screen_lock = o.opt { type = t.bool; description = "Lock when Spectra's screen lock engages (the shell tells the service)."; rust = true; };
    on_suspend = o.opt { type = t.bool; description = "Lock before suspend and hibernate (logind)."; rust = true; };
  }; };
  d.Match = t.enum [ "domain" "host" "starts_with" "exact" "regex" "never" ];
  d.Modes = t.submodule { options = {
    sharing = o.opt { type = d.Privacy; description = "What the vault shows while the screen is shared.\n\n- `shown`\n- `hidden`: Names only: no usernames, hosts or codes; Show refuses."; rust = "hidden"; };
  }; };
  d.Passkeys = t.submodule { options = {
    debug = o.opt { type = t.bool; description = "Log one line per passkey request to the service log: RP id, how many\ncredentials the RP allowed, the chosen credential's id prefix and\naccount, the flags and counter sent, whether a user handle went out.\nNever keys, user handles, names or e-mail addresses. Also\n`SPECTRA_VAULT_DEBUG=1`."; rust = false; };
    enable = o.opt { type = t.bool; description = "Serve the vault's passkeys (off by default; needs the helper)."; rust = false; };
    socket = o.opt { type = t.str; description = "The helper's socket."; rust = "/run/spectra-fido/helper.sock"; };
    verify = o.opt { type = d.Verify; description = "How a passkey request verifies the user.\n\n- `unlock`: An unlocked vault and Continue in the sheet count (like Bitwarden's browser extension).\n- `always`: The PIN or master password in the sheet, every time."; rust = "unlock"; };
  }; };
  d.Placement = t.enum [ "float" "tile" "rules" ];
  d.Privacy = t.enum [ "shown" "hidden" ];
  d.Session = t.submodule { options = {
    signed_in_target = o.opt { type = t.bool; description = "Start the systemd user target `spectra-signed-in.target` on the\nfirst unlock of a session, so apps behind it (`WantedBy` it) start\nonce you're signed in. Nothing happens without a systemd user manager."; rust = true; };
  }; };
  d.Show = t.enum [ "focus" "key" ];
  d.Ssh = t.submodule { options = {
    ask = o.opt { type = d.SshAsk; description = "Where the question shows.\n\n- `sheet`: The vault's own sheet (the sheets app) on the focused monitor; \"Allow for this session\" lasts until the vault locks.\n- `shell`: A card in Spectra's shell; \"10 min\" remembers a key that long."; rust = "sheet"; };
    confirm = o.opt { type = d.Confirm; description = "When the agent asks before a key signs.\n\n- `always`: Every signature (a card in the shell).\n- `session`: Once per key until the vault locks.\n- `never`: Never asks."; rust = "always"; };
    enable = o.opt { type = t.bool; description = "The SSH agent (SSH_AUTH_SOCK is yours to point at it)."; rust = false; };
  }; };
  d.SshAsk = t.enum [ "sheet" "shell" ];
  d.Suggest = t.enum [ "app" "bubble" ];
  d.Sync = t.submodule { options = {
    refresh_min = o.opt { type = (t.ints.between 5 1440); description = "Minutes between syncs while unlocked."; rust = 30; };
  }; };
  d.Totp = t.enum [ "auto" "bubble" "clipboard" "off" ];
  d.Trigger = t.enum [ "focus" "key" ];
  d.Typing = t.submodule { options = {
    delay_ms = o.opt { type = (t.ints.between 100 5000); description = "The wait before typing; the focused window must still be the one asked for."; rust = 300; };
    enable = o.opt { type = t.bool; description = "Typing into the focused window at all (off by default)."; rust = false; };
    enter = o.opt { type = t.bool; description = "Press Enter after the password (\"type login\")."; rust = false; };
  }; };
  d.Unlock = t.submodule { options = {
    fingerprint = o.opt { type = d.Fingerprint; description = "`[unlock.fingerprint]`: a finger on the reader (fprintd) unlocks."; };
    keyring = o.opt { type = t.bool; description = "Keep each account's user key in the session keyring and unlock from it."; rust = false; };
  }; };
  d.Verify = t.enum [ "unlock" "always" ];
  d.Window = t.submodule { options = {
    close = o.opt { type = d.Close; description = "What closing it does.\n\n- `hide`: Hides it: the process stays, reopening is instant.\n- `quit`: Ends the app process."; rust = "hide"; };
    decorations = o.opt { type = d.Decorations; description = "The window's title bar and buttons (`auto`: its own buttons on a\nfloating desktop, none on a tiling one).\n\n- `auto`: The window's own minimize, maximize and close in its header on a floating desktop (KDE, GNOME) and nothing on a tiling one (Hyprland, sway, niri, river).\n- `app`: Always the window's own buttons (no desktop title bar).\n- `system`: The desktop's title bar.\n- `none`: Neither (the header still moves the window, the edges resize)."; rust = "auto"; };
    window = o.opt { type = d.Placement; description = "How it opens (it reopens as left per monitor, except with \"rules\").\n\n- `float`: Floating, centred, about 1760x1040 (at most 80 % of the monitor).\n- `tile`: Hyprland places it.\n- `rules`: Spectra adds nothing (your window rules)."; rust = "float"; };
  }; };
in
{
  accounts = o.opt { type = (t.listOf d.AccountEntry); description = "Declared accounts: locked in the app, signed in there."; };
  autofill = o.opt { type = d.Autofill; description = "`[autofill]`: the bubble at the focused login field."; };
  browser = o.opt { type = d.Browser; description = "`[browser]`: the Spectra browser extension (Firefox, Zen)."; };
  clipboard = o.opt { type = d.Clipboard; description = "`[clipboard]`: copied secrets."; };
  enable = o.opt { type = t.bool; description = "The vault on (in vault.toml on unless set; the service keeps running\nwhile on)."; rust = true; };
  fill = o.opt { type = d.Fill; description = "`[fill]`: the Fill hotkey."; };
  lock = o.opt { type = d.Lock; description = "`[lock]`: when the vault locks itself."; };
  modes = o.opt { type = d.Modes; description = "`[modes]`: what shows in modes (sharing)."; };
  passkeys = o.opt { type = d.Passkeys; description = "`[passkeys]`: passkeys through the FIDO helper."; };
  session = o.opt { type = d.Session; description = "`[session]`: the vault's part in the login session."; };
  ssh = o.opt { type = d.Ssh; description = "`[ssh]`: the SSH agent."; };
  sync = o.opt { type = d.Sync; description = "`[sync]`: syncing with the server."; };
  type = o.opt { type = d.Typing; description = "`[type]`: typing into the focused window."; };
  unlock = o.opt { type = d.Unlock; description = "`[unlock]`: how it unlocks."; };
  window = o.opt { type = d.Window; description = "`[window]`: the Passwords app's window."; };
}
