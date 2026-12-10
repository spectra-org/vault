#!/usr/bin/env bash
# The Fill hotkey's AT-SPI adapter (105 autofill) against real apps, fully
# isolated: a private Xvfb (explicit free display, abstract socket only), a
# private session bus with no service activation, a private accessibility
# bus (dbus-daemon with at-spi's config + at-spi2-registryd), a fake
# org.a11y.Bus on that session bus, temp HOME/profiles. Wayland, the real X
# display, Hyprland and the real buses are unset. Throwaway login forms only.
#   nix develop -c tools/vault-test/atspi.sh [gtk3 gtk4 qt qs chromium firefox firefox-bubble authelia electron qutebrowser qutebrowser-bridge chromium-late firefox-late firefox-cost electron-cost chromium-cost]
# (*-cost: the focus watcher's CPU, wakeups and the bus traffic while typing into a search field)
# (*-late: org.a11y.Status starts off and is turned on once the app runs:
# does a running app pick it up without a restart?)
# (qs: a Spectra app's sign-in form, the kit's AccountUserPass in Quickshell;
# the kit's qml from KIT_QML, default ../kit/qml beside this repo.)
# (default: gtk3 qt). Each app: its focused password field must come back as
# Password (browsers: with the page host 127.0.0.1); gtk3 also once through
# org.a11y.Bus.GetAddress instead of AT_SPI_BUS_ADDRESS.
set -euo pipefail
cd "$(dirname "$0")/../.."
apps=("${@:-gtk3 qt}")
read -r -a apps <<<"${apps[*]}"

# The test binary (the gated live test in autofill/atspi/live_tests.rs).
# ATSPI_BIN, ATSPI_CLOSURE (a store-paths file) and ATSPI_CORE (at-spi2-core):
# given ones instead of cargo and nix (the flake check app-qutebrowser-autofill).
bin=${ATSPI_BIN:-}
[ -n "$bin" ] || bin=$(cargo test -q -p spectra-vault --lib --no-run --message-format=json 2>/dev/null |
    grep -o '"executable":"[^"]*/spectra_vault-[^"]*"' | tail -1 | cut -d\" -f4)
[ -x "$bin" ] || {
    echo "atspi.sh: no test binary" >&2
    exit 1
}

pk=(nixpkgs#at-spi2-core nixpkgs#xvfb nixpkgs#dbus nixpkgs#xdotool nixpkgs#python3
    nixpkgs#python3Packages.pygobject3 nixpkgs#gtk3 nixpkgs#gtk4 nixpkgs#gobject-introspection)
for a in "${apps[@]}"; do
    case $a in
    qt) pk+=(nixpkgs#qt6.qtdeclarative nixpkgs#qt6.qtbase) ;;
    chromium | chromium-late | chromium-cost) pk+=(nixpkgs#chromium) ;;
    firefox | firefox-late | firefox-cost | firefox-bubble | authelia) pk+=(nixpkgs#firefox-unwrapped) ;;
    electron | electron-cost) pk+=(nixpkgs#electron) ;;
    qutebrowser | qutebrowser-bridge) [ -n "${QUTEBROWSER:-}" ] || pk+=(nixpkgs#qutebrowser) ;;
    esac
    # A missing hook only shows later as fields and origins that never come.
    [ "$a" != qutebrowser-bridge ] || [ -f hooks/qutebrowser.py ] || {
        echo "atspi.sh: FAILED: no hooks/qutebrowser.py" >&2
        exit 1
    }
done
[ "${STANDIN:-}" = qt ] && pk+=(nixpkgs#qt6.qtdeclarative nixpkgs#qt6.qtbase)
if [ -n "${ATSPI_CLOSURE:-}" ]; then
    closure=$(cat "$ATSPI_CLOSURE") atspi=$ATSPI_CORE
else
    outs=$(nix build --no-link --print-out-paths --inputs-from . "${pk[@]}")
    closure=$(nix path-info -r $outs)
    atspi=$(echo "$outs" | grep at-spi2-core | head -1)
fi
P="" GI="" PY="" QML="" QTP=""
for o in $closure; do
    case $o in *-python3-3* | *-xvfb-* | *-dbus-1* | *-xdotool-* | *-qtdeclarative-* | *-chromium-* | *-firefox-* | *-electron-* | *-qutebrowser-*)
        [ -d "$o/bin" ] && P="$P:$o/bin"
        ;;
    esac
    [ -d "$o/lib/girepository-1.0" ] && GI="$GI:$o/lib/girepository-1.0"
    for d in "$o"/lib/python3*/site-packages; do [ -d "$d" ] && PY="$PY:$d"; done
    [ -d "$o/lib/qt-6/qml" ] && QML="$QML:$o/lib/qt-6/qml"
    [ -d "$o/lib/qt-6/plugins" ] && QTP="$QTP:$o/lib/qt-6/plugins"
done

# An explicit free display: no lock file, no socket (file or abstract).
disp=""
for n in $(seq 211 260); do
    [ -e "/tmp/.X$n-lock" ] || [ -e "/tmp/.X11-unix/X$n" ] && continue
    grep -q "@/tmp/.X11-unix/X$n\$" /proc/net/unix && continue
    disp=$n && break
done
[ -n "$disp" ] || {
    echo "atspi.sh: no free display" >&2
    exit 1
}

work=$(mktemp -d /tmp/spectra-atspi-XXXXXX)
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/home" "$work/www" "$work/el"
cat >"$work/session.conf" <<'EOF'
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><keep_umask/><listen>unix:tmpdir=/tmp</listen>
<auth>EXTERNAL</auth><policy context="default"><allow send_destination="*" eavesdrop="true"/>
<allow eavesdrop="true"/><allow own="*"/></policy></busconfig>
EOF
cat >"$work/a11ybus.py" <<'EOF'
# org.a11y.Bus on the private session bus: the private a11y bus's address;
# org.a11y.Status says enabled (Qt, Firefox ask); A11Y_OFF=1 starts it off,
# a Set turns it on (with PropertiesChanged, as the real bus launcher).
import os, sys
from gi.repository import Gio, GLib
XML = """<node><interface name="org.a11y.Bus"><method name="GetAddress"><arg type="s" direction="out"/></method></interface>
<interface name="org.a11y.Status"><property name="IsEnabled" type="b" access="readwrite"/><property name="ScreenReaderEnabled" type="b" access="read"/></interface></node>"""
node = Gio.DBusNodeInfo.new_for_xml(XML)
state = {"on": os.environ.get("A11Y_OFF") != "1"}
def call(conn, sender, path, iface, method, params, inv): inv.return_value(GLib.Variant("(s)", (sys.argv[1],)))
def prop(conn, sender, path, iface, name): return GLib.Variant("b", state["on"] if name == "IsEnabled" else False)
def setp(conn, sender, path, iface, name, value):
    state["on"] = value.get_boolean()
    conn.emit_signal(None, path, "org.freedesktop.DBus.Properties", "PropertiesChanged",
        GLib.Variant("(sa{sv}as)", (iface, {name: value}, [])))
    return True
def got(conn, name):
    for i in node.interfaces: conn.register_object("/org/a11y/bus", i, call, prop, setp)
Gio.bus_own_name(Gio.BusType.SESSION, "org.a11y.Bus", 0, got, None, None)
GLib.MainLoop().run()
EOF
cat >"$work/gtk3.py" <<'EOF'
import gi; gi.require_version("Gtk", "3.0"); from gi.repository import Gtk
w = Gtk.Window(title="Test login"); b = Gtk.Box(orientation=1); u = Gtk.Entry(); p = Gtk.Entry()
p.set_visibility(False); b.add(u); b.add(p); w.add(b); w.show_all(); p.grab_focus(); Gtk.main()
EOF
cat >"$work/gtk4.py" <<'EOF'
import gi; gi.require_version("Gtk", "4.0"); from gi.repository import Gtk, GLib
app = Gtk.Application(application_id="org.spectra.TestLogin")
def act(a):
    w = Gtk.ApplicationWindow(application=a, title="Test login"); b = Gtk.Box(orientation=1)
    u = Gtk.Entry(); p = Gtk.PasswordEntry(); b.append(u); b.append(p); w.set_child(b); w.present()
    GLib.timeout_add(300, lambda: (p.grab_focus(), False)[1])
app.connect("activate", act); app.run(None)
EOF
cat >"$work/qt.qml" <<'EOF'
import QtQuick
import QtQuick.Controls
import QtQuick.Window
Window { visible: true; width: 300; height: 200; title: "Test login"
  Column { TextField { placeholderText: "user" } TextField { echoMode: TextInput.Password; focus: true; Component.onCompleted: forceActiveFocus() } } }
EOF
if [[ " ${apps[*]} " == *" qs "* ]]; then
    kit=${KIT_QML:-$PWD/../kit/qml}
    QS=${QS:-$(command -v qs || true)}
    [ -d "$kit" ] && [ -n "$QS" ] || {
        echo "atspi.sh: qs needs qs and the kit's qml (KIT_QML)" >&2
        exit 1
    }
    export QS
    mkdir -p "$work/qs"
    ln -s "$(cd "$kit" && pwd)" "$work/qs/qml"
    cat >"$work/qs/shell.qml" <<'EOF'
import Quickshell
import QtQuick
import "qml/core"
import "qml/designs/minimal/accounts"
ShellRoot {
    FloatingWindow {
        implicitWidth: 668; implicitHeight: 300; visible: true; color: Theme.surface; title: "Test login"
        AccountUserPass { id: up; x: 24; y: 24; width: 620; fillClass: "" }
        Timer { interval: 500; running: true; onTriggered: up.children[1].children[1].children[0].forceActiveFocus() }
    }
}
EOF
fi
cat >"$work/www/login.html" <<'EOF'
<!doctype html><title>Test login</title><form><input name="username" autocomplete="username">
<input id="p" type="password" name="password"><button>Sign in</button></form><script>document.getElementById('p').focus()</script>
EOF
# Shaped like GitHub's sign-in: the user name autofocused, the password in
# its own wrapper with a "Forgot password?" link, hidden inputs, a passkey
# button; the script moves the focus to the password.
cat >"$work/www/github.html" <<'EOF'
<!doctype html><html lang="en"><head><meta charset="utf-8"><title>Sign in to GitHub · GitHub</title></head>
<body class="logged-out session-authentication"><div class="logged-out env-production page-responsive">
<a href="#start-of-content" class="px-2 py-4 show-on-focus js-skip-to-content">Skip to content</a>
<div class="header header-logged-out width-full pt-5 pb-4" role="banner"><div class="container clearfix width-full text-center">
<a class="header-logo" href="/" aria-label="Homepage"><svg height="48" viewBox="0 0 24 24" width="48"><path d="M12 1C5.9 1 1 5.9 1 12"></path></svg></a></div></div>
<div id="start-of-content" class="show-on-focus"></div><div class="application-main">
<main><div class="auth-form px-3" id="login"><input type="hidden" name="ga_id" class="js-octo-ga-id-input">
<div class="auth-form-header p-0"><h1>Sign in to GitHub</h1></div><div id="js-flash-container" class="flash-container"></div>
<div class="flash js-transform-notice" hidden><button class="flash-close js-flash-close" type="button" aria-label="Dismiss this message">x</button></div>
<div class="auth-form-body mt-3"><form data-turbo="false" action="/session" accept-charset="UTF-8" method="post">
<input type="hidden" name="authenticity_token" value="x" autocomplete="off">
<input type="hidden" name="add_account" id="add_account" autocomplete="off">
<label for="login_field">Username or email address</label>
<input type="text" name="login" id="login_field" class="form-control input-block js-login-field" autocapitalize="off" autocorrect="off" autocomplete="username" autofocus="autofocus" required="required">
<div class="position-relative"><label for="password">Password</label>
<input type="password" name="password" id="password" class="form-control form-control input-block js-password-field" autocomplete="current-password" required="required">
<input type="hidden" name="webauthn-conditional" value="undefined"><input type="hidden" class="js-support" name="javascript-support" value="unknown">
<input type="hidden" class="js-webauthn-support" name="webauthn-support" value="unknown">
<input type="hidden" name="return_to" id="return_to" value="https://github.com/login" autocomplete="off">
<input class="form-control" type="text" name="required_field_7f2a" hidden="hidden">
<input type="hidden" name="timestamp" value="1" class="form-control"><input type="hidden" name="timestamp_secret" value="x" class="form-control">
<input type="submit" name="commit" value="Sign in" class="btn btn-primary btn-block js-sign-in-button" data-disable-with="Signing in…">
<a class="label-link position-absolute top-0 right-0" id="forgot-password" tabindex="0" href="/password_reset">Forgot password?</a>
</div></form><div class="login-callout mt-3"><div class="d-flex flex-column"><p class="mb-0">or</p>
<button type="button" class="btn-link js-webauthn-login-button">Sign in with a passkey</button></div></div></div>
<div class="login-callout mt-3"><p>New to GitHub? <a href="/signup">Create an account</a></p></div></div></main></div>
<footer role="contentinfo"><ul><li><a href="/site/terms">Terms</a></li><li><a href="/site/privacy">Privacy</a></li><li><a href="/contact">Contact GitHub Support</a></li></ul></footer>
</div><script>document.getElementById("password").focus();
for (const id of ["login_field", "password"]) document.getElementById(id).addEventListener("change", () => fetch("/filled?login=" + encodeURIComponent(login_field.value) + "&password=" + encodeURIComponent(password.value)));</script></body></html>
EOF
# Shaped like Authelia's sign-in: the user name autofocused while loading.
cat >"$work/www/authelia.html" <<'EOF'
<!doctype html><title>Login - Authelia</title><form><div class="MuiFormControl-root">
<input id="username-textfield" name="username" type="text" autocomplete="username" autofocus></div>
<div class="MuiFormControl-root"><input id="password-textfield" name="password" type="password" autocomplete="current-password"></div>
<button type="submit">Sign in</button></form>
EOF
cat >"$work/www/search.html" <<'EOF'
<!doctype html><title>Search</title><input id="q" type="search" name="q"><script>document.getElementById('q').focus()</script>
EOF
cat >"$work/el/main.js" <<'EOF'
const { app, BrowserWindow } = require('electron');
app.commandLine.appendSwitch('force-renderer-accessibility');
app.whenReady().then(() => new BrowserWindow({ width: 500, height: 400 }).loadURL(process.env.PAGE));
EOF
echo '{"name":"el","main":"main.js"}' >"$work/el/package.json"

cat >"$work/inner.sh" <<'EOF'
# Inside the private session bus: one app, then the Rust probe.
set -u
trap 'kill $(jobs -p) 2>/dev/null; wait 2>/dev/null' EXIT
w=$WORK
rm -f "$w/a11y.addr" # the round before's bus is gone
dbus-daemon --config-file="$ATSPI/share/defaults/at-spi2/accessibility.conf" --nofork --print-address=3 3>"$w/a11y.addr" 2>/dev/null &
for _ in $(seq 50); do [ -s "$w/a11y.addr" ] && break; sleep 0.1; done
export AT_SPI_BUS_ADDRESS=$(head -1 "$w/a11y.addr")
late=0; case $APP in *-late) late=1 ;; esac
# The late modes: the switch starts off (no GNOME_ACCESSIBILITY either) and
# is turned on once the app runs, as at a login where the vault comes late.
A11Y_OFF=$late python3 "$w/a11ybus.py" "$AT_SPI_BUS_ADDRESS" 2>/dev/null &
"$ATSPI/libexec/at-spi2-registryd" --use-gnome-session=false >/dev/null 2>&1 &
Xvfb ":$DISP" -screen 0 1280x900x24 -nolisten tcp -nolisten unix >/dev/null 2>&1 &
sleep 1
export DISPLAY=":$DISP" GDK_BACKEND=x11 QT_QPA_PLATFORM=xcb GNOME_ACCESSIBILITY=1 QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1 \
    GTK_A11Y=atspi GIO_USE_VFS=local GTK_USE_PORTAL=0 GSK_RENDERER=cairo LIBGL_ALWAYS_SOFTWARE=1
[ $late = 1 ] && unset GNOME_ACCESSIBILITY QT_LINUX_ACCESSIBILITY_ALWAYS_ON
python3 -m http.server -d "$w/www" -b 127.0.0.1 "$PORT" >/dev/null 2>"$w/http.log" &
export PAGE="http://127.0.0.1:$PORT/login.html"
host="" wait_s=4 want=password
case $APP in
gtk3) python3 "$w/gtk3.py" >"$w/app.log" 2>&1 & ;;
gtk4) python3 "$w/gtk4.py" >"$w/app.log" 2>&1 & ;;
qt) qml "$w/qt.qml" >"$w/app.log" 2>&1 & ;;
qs) env -u QML_IMPORT_PATH -u QML2_IMPORT_PATH -u QT_PLUGIN_PATH "$QS" -p "$w/qs/shell.qml" >"$w/app.log" 2>&1 & ;;
chromium) chromium --user-data-dir="$w/chr" --no-first-run --no-default-browser-check --disable-gpu \
    --force-renderer-accessibility --ozone-platform=x11 --password-store=basic "$PAGE" >"$w/app.log" 2>&1 &
    host=127.0.0.1 wait_s=10 ;;
# FIREFOX: another Gecko browser (Zen's unwrapped binary); its welcome skipped.
firefox | firefox-bubble) mkdir -p "$w/ff"
    printf 'user_pref("zen.welcome-screen.seen", true);\nuser_pref("browser.startup.homepage_override.mstone", "ignore");\n' >"$w/ff/user.js"
    "${FIREFOX:-firefox}" -profile "$w/ff" -no-remote --new-instance "$PAGE" >"$w/app.log" 2>&1 &
    host=127.0.0.1 wait_s=12 ;;
authelia) mkdir -p "$w/ff"; firefox -profile "$w/ff" -no-remote --new-instance "http://127.0.0.1:$PORT/authelia.html" >"$w/app.log" 2>&1 &
    host=127.0.0.1 wait_s=12 want=text ;;
electron) electron --ozone-platform=x11 --disable-gpu "$w/el" >"$w/app.log" 2>&1 &
    host=127.0.0.1 wait_s=10 ;;
qutebrowser | qutebrowser-bridge) export PAGE="http://127.0.0.1:$PORT/github.html" QT_QUICK_BACKEND=software
    # -bridge: the vault's hook in config.py reports the page origin.
    # Its own basedir per round: one left by a qutebrowser killed in the round
    # before brings up its crash dialog ("Whoops!"), which takes the focus.
    qb=$w/qb-$APP
    mkdir -p "$qb/config"
    [ "$APP" = qutebrowser-bridge ] && printf 'config.load_autoconfig(False)\nconfig.source("%s")\n' \
        "$REPO/hooks/qutebrowser.py" >"$qb/config/config.py"
    SPECTRA_VAULT_DEBUG=1 "${QUTEBROWSER:-qutebrowser}" --basedir "$qb" -s qt.args '["disable-gpu"]' "$PAGE" >"$w/app.log" 2>&1 &
    wait_s=20 ;; # no page address: Qt's bridge has no Document interface
chromium-late) chromium --user-data-dir="$w/chr" --no-first-run --no-default-browser-check --disable-gpu \
    --ozone-platform=x11 --password-store=basic "$PAGE" >"$w/app.log" 2>&1 &
    host=127.0.0.1 wait_s=10 ;;
firefox-late) mkdir -p "$w/ff"; firefox -profile "$w/ff" -no-remote --new-instance "$PAGE" >"$w/app.log" 2>&1 &
    host=127.0.0.1 wait_s=12 ;;
esac
pid=$!
case $APP in *-cost)
    # The watcher's cost (105): typing into a field that is no login field.
    export PAGE="http://127.0.0.1:$PORT/search.html"
    case $APP in
    firefox-cost) mkdir -p "$w/ff"; firefox -profile "$w/ff" -no-remote --new-instance "$PAGE" >"$w/app.log" 2>&1 & ;;
    electron-cost) electron --ozone-platform=x11 --disable-gpu "$w/el" >"$w/app.log" 2>&1 & ;;
    chromium-cost) chromium --user-data-dir="$w/chr" --no-first-run --no-default-browser-check --disable-gpu \
        --force-renderer-accessibility --ozone-platform=x11 --password-store=basic "$PAGE" >"$w/app.log" 2>&1 & ;;
    esac
    sleep 12
    for x in $(xdotool search --onlyvisible --name . 2>/dev/null); do xdotool windowfocus "$x" 2>/dev/null; done
    SPECTRA_VAULT_ATSPI_COST=24 "$BIN" autofill::atspi::live_tests::watcher_cost --nocapture >"$w/cost.log" 2>&1 &
    wpid=$!
    sleep 4
    stats() { # CPU ticks (all threads), context switches (all threads)
        local t c=0
        t=$(awk '{print $14 + $15}' /proc/$wpid/stat)
        for s in /proc/$wpid/task/*/status; do
            c=$((c + $(awk '/ctxt_switches/ {n += $2} END {print n}' "$s")))
        done
        echo "$t $c"
    }
    read -r t0 c0 < <(stats)
    dbus-monitor --address "$AT_SPI_BUS_ADDRESS" --profile >"$w/bus.log" 2>/dev/null &
    mpid=$!
    xdotool type --delay 100 "$(printf 'the quick brown fox jumps over the lazy dog %.0s' 1 2 3)"
    read -r t1 c1 < <(stats)
    kill $mpid 2>/dev/null
    secs=13
    msgs=$(grep -c '^sig\|^mc\|^mr\|^err' "$w/bus.log" || true)
    tick=$(getconf CLK_TCK)
    echo "== $APP: typing 132 characters (~$secs s) into a search field"
    echo "watcher CPU: $(((t1 - t0) * 1000 / tick)) ms; context switches: $((c1 - c0)) ($(((c1 - c0) / secs))/s; totals before $t0 ticks, $c0 switches)"
    echo "accessibility bus, all messages: $msgs ($((msgs / secs))/s)"
    wait $wpid
    grep cost: "$w/cost.log"
    exit 0
    ;;
esac
sleep "$wait_s"
# No window manager: give the window the X input focus.
for x in $(xdotool search --onlyvisible --name . 2>/dev/null); do xdotool windowfocus "$x" 2>/dev/null; done
sleep 1.5
run() { SPECTRA_VAULT_ATSPI_PID=$pid SPECTRA_VAULT_ATSPI_WANT=$want SPECTRA_VAULT_ATSPI_HOST=$host \
    SPECTRA_VAULT_FILL_DEBUG=1 "$BIN" autofill::atspi::live_tests::focused --nocapture 2>&1 | grep -E "at-spi|test result|panicked|assert"; }
echo "== $APP (pid $pid)"
run
# The autofocused user name only: a text field (the password nearby).
[ "$APP" = authelia ] && exit 0
if [ $late = 1 ]; then
    # Does turning the switch on reach an app that is already running?
    python3 -c 'from gi.repository import Gio, GLib
Gio.bus_get_sync(Gio.BusType.SESSION).call_sync("org.a11y.Bus", "/org/a11y/bus", "org.freedesktop.DBus.Properties", "Set",
    GLib.Variant("(ssv)", ("org.a11y.Status", "IsEnabled", GLib.Variant("b", True))), None, 0, -1, None)'
    sleep 4
    for x in $(xdotool search --onlyvisible --name . 2>/dev/null); do xdotool windowfocus "$x" 2>/dev/null; done
    sleep 1
    echo "== $APP after IsEnabled false -> true (no restart)"
    run
    exit 0
fi
if [ "$APP" = gtk3 ]; then echo "== $APP via org.a11y.Bus.GetAddress"; (unset AT_SPI_BUS_ADDRESS; run); fi
# The focus watcher (105 round 3, AF1): it listens while the focus moves
# to the user name (Shift+Tab) and back to the password (Tab).
echo "== $APP: the focus watcher"
SPECTRA_VAULT_ATSPI_WATCH=1 SPECTRA_VAULT_ATSPI_PID=$pid SPECTRA_VAULT_FILL_DEBUG=1 \
    "$BIN" autofill::atspi::live_tests::watcher --nocapture >"$w/watch.log" 2>&1 &
wpid=$!
sleep 2
for _ in 1 2; do xdotool key shift+Tab; sleep 0.7; xdotool key Tab; sleep 0.7; done
wait $wpid
grep -E "watch:|autofill:|test result|panicked|assert" "$w/watch.log"
# The bubble's round in Firefox without the extension: the keyboard to the
# bubble's stand-in (its entry focused) and back, the login typed.
if [ "$APP" = firefox-bubble ]; then
    # STANDIN=qt: a Qt Quick window as the stand-in (the sheets app is Qt).
    if [ "${STANDIN:-}" = qt ]; then qml "$w/qt.qml" >/dev/null 2>&1 & else python3 "$w/gtk3.py" >/dev/null 2>&1 & fi
    sleep 2
    away=$(xdotool search --onlyvisible --pid $! 2>/dev/null | head -1)
    back=$(xdotool search --onlyvisible --pid $pid 2>/dev/null | head -1)
    xdotool windowfocus "$back"
    sleep 0.5
    echo "== $APP: the bubble, Other logins…, the keyboard away and back, typed"
    SPECTRA_VAULT_ATSPI_FF=1 SPECTRA_VAULT_ATSPI_PID=$pid SPECTRA_VAULT_ATSPI_AWAY=$away \
        SPECTRA_VAULT_ATSPI_BACK=$back SPECTRA_VAULT_ATSPI_ORIGIN="http://127.0.0.1:$PORT" \
        "$BIN" autofill::atspi::firefox_live_tests --nocapture >"$w/ff.log" 2>&1 &
    bpid=$!
    sleep 2
    xdotool key shift+Tab
    wait $bpid
    grep -E "ff:|autofill|test result|panicked" "$w/ff.log"
fi
# The bubble end to end (the watcher into the service's Core with fake
# accounts) where the page tells no address (qutebrowser).
if [ "${APP%-bridge}" = qutebrowser ]; then
    # Another app's window as the bubble's layer when it takes the keyboard.
    python3 "$w/gtk3.py" >/dev/null 2>&1 &
    sleep 2
    away=$(xdotool search --onlyvisible --pid $! 2>/dev/null | head -1)
    back=$(xdotool search --onlyvisible --pid $pid 2>/dev/null | head -1)
    xdotool windowfocus "$back"
    sleep 0.5
    origin=""
    if [ "$APP" = qutebrowser-bridge ]; then
        origin="http://127.0.0.1:$PORT"
        echo "== $APP: the bridge file: $(cat "$w/spectra-vault/qutebrowser/$pid" 2>&1)"
        echo "== $APP: the bubble with the page's login, a pick"
    else
        echo "== $APP: the bubble, Other logins…, a pick in the search"
    fi
    SPECTRA_VAULT_ATSPI_ORIGIN=$origin SPECTRA_VAULT_ATSPI_QUTE=1 SPECTRA_VAULT_ATSPI_PID=$pid SPECTRA_VAULT_ATSPI_AWAY=$away \
        SPECTRA_VAULT_ATSPI_BACK=$back SPECTRA_VAULT_FILL_DEBUG=1 \
        "$BIN" autofill::atspi::qute_live_tests --nocapture >"$w/qute.log" 2>&1 &
    bpid=$!
    sleep 2
    xdotool key shift+Tab
    wait $bpid
    grep -E "qute:|autofill|test result|panicked" "$w/qute.log"
    if [ "$APP" = qutebrowser-bridge ]; then
        # The page reports its fields' values on change (a throwaway login).
        sleep 1
        if grep -q "GET /filled?login=octo&password=pw-octo " "$w/http.log"; then
            echo "bridge: ok: the page has the user name and the password (by the DOM)"
        else
            echo "bridge: FAILED: the page's fields: $(grep -o 'GET /filled[^ ]*' "$w/http.log" | tail -1)"
        fi
        grep -E -A3 "spectra vault: (fill|no fill)|Traceback" "$w/app.log" | sed 's/^/bridge: /'
        # A fill for another origin is refused.
        python3 -c 'import socket,sys; s=socket.socket(socket.AF_UNIX); s.settimeout(5); s.connect(sys.argv[1]); s.sendall(b"{\"origin\":\"https://evil.test\",\"password\":\"x\"}\n"); a=s.recv(200); print("bridge:", "ok: another origin refused" if b"another page" in a else "FAILED: %r" % a)' "$w/spectra-vault/qutebrowser/$pid.sock" 2>&1 | tail -1
        # No window of it has the focus: the origin goes.
        xdotool windowfocus "$away"
        sleep 0.8
        if [ -e "$w/spectra-vault/qutebrowser/$pid" ]; then
            echo "bridge: FAILED: the origin stays while qutebrowser is not focused"
        else
            echo "bridge: ok: no origin while qutebrowser is not focused"
        fi
        # Back, a new tab on another origin (localhost), the tab before.
        origin_is() {
            local got
            got=$(cat "$w/spectra-vault/qutebrowser/$pid" 2>/dev/null)
            if [ "$got" = "$1" ]; then echo "bridge: ok: $2"; else echo "bridge: FAILED: $2 (got '$got')"; fi
        }
        xdotool windowfocus "$back"
        sleep 0.8
        origin_is "http://127.0.0.1:$PORT" "the origin again with the focus"
        "${QUTEBROWSER:-qutebrowser}" --basedir "$qb" ":open -t http://localhost:$PORT/github.html" >/dev/null 2>&1
        sleep 3
        origin_is "http://localhost:$PORT" "a new tab's origin"
        "${QUTEBROWSER:-qutebrowser}" --basedir "$qb" ":tab-prev" >/dev/null 2>&1
        sleep 1
        origin_is "http://127.0.0.1:$PORT" "the previous tab's origin"
        "${QUTEBROWSER:-qutebrowser}" --basedir "$qb" ":open http://localhost:$PORT/login.html" >/dev/null 2>&1
        sleep 2
        origin_is "http://localhost:$PORT" "the same tab, another address"
        grep -c "spectra vault: origin" "$w/app.log" | sed 's/^/bridge: origin changes written: /'
    fi
fi
EOF

port=$((20000 + RANDOM % 20000))
for a in "${apps[@]}"; do
    env -u WAYLAND_DISPLAY -u DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE -u DBUS_SESSION_BUS_ADDRESS \
        -u AT_SPI_BUS_ADDRESS -u SESSION_MANAGER -u NO_AT_BRIDGE -u GTK_A11Y -u XDG_SESSION_ID \
        PATH="${P#:}:$PATH" GI_TYPELIB_PATH="${GI#:}" PYTHONPATH="${PY#:}" \
        QML_IMPORT_PATH="${QML#:}" QML2_IMPORT_PATH="${QML#:}" QT_PLUGIN_PATH="${QTP#:}" \
        HOME="$work/home" XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/home/.config" XDG_CACHE_HOME="$work/home/.cache" \
        QS="${QS:-}" REPO="$PWD" WORK="$work" ATSPI="$atspi" DISP="$disp" PORT="$port" APP="$a" BIN="$bin" \
        timeout 120 dbus-run-session --config-file="$work/session.conf" -- bash "$work/inner.sh"
done
