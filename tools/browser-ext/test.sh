#!/bin/sh
# Headless end-to-end check of the browser extension (115): Firefox (the
# flake's nixpkgs) with the extension as a temporary add-on (web-ext run),
# a throwaway profile and HOME, the real spectra-browser-host, and a fake
# vault that also serves a login page. Two rounds: a page that focuses its
# user name field later, and an Authelia-shaped one that autofocuses it
# while loading (before the content script runs). Each passes when the
# extension reported the focused user name field, filled alice / pw-test
# by DOM, and caught the page's submit. Never touches your browsers,
# profiles or vault: own HOME, own SPECTRA_SOCKET, a private D-Bus, no
# display.
# Run from the repo: nix develop -c tools/browser-ext/test.sh
# Another build of the add-on (e.g. a signed XPI unpacked):
# SPECTRA_EXT_DIR=<dir> SPECTRA_EXT_ID=<its gecko id> tools/browser-ext/test.sh
# (FIREFOX, WEB_EXT: prebuilt binaries, e.g. inside tools/sandbox)
set -eu
cd "$(dirname "$0")/../.."
T=/tmp/spectra-browser-test
ext=$(realpath "${SPECTRA_EXT_DIR:-apps/browser/extension}")
ext_id=${SPECTRA_EXT_ID:-browser@spectra-org.github.io}

cargo build -q -p spectra-browser-host --bin spectra-browser-host --example fake_vault
target=${CARGO_TARGET_DIR:-target}
host=$(realpath "$target/debug/spectra-browser-host")
firefox=${FIREFOX:-$(nix build --inputs-from . --no-link --print-out-paths nixpkgs#firefox)/bin/firefox}
webext=${WEB_EXT:-$(nix build --inputs-from . --no-link --print-out-paths nixpkgs#web-ext)/bin/web-ext}

round() { # page: "" (focused later) | autofocus
    rm -rf /tmp/spectra-browser-test
    mkdir -p "$T/home/.mozilla/native-messaging-hosts" "$T/profile"
    cat >"$T/home/.mozilla/native-messaging-hosts/spectra_browser.json" <<EOF
{"name": "spectra_browser", "description": "Spectra (test)", "path": "$host", "type": "stdio", "allowed_extensions": ["$ext_id"]}
EOF
    "$target/debug/examples/fake_vault" "$T/s-vault" "$1" >"$T/vault.log" 2>&1 &
    vault=$!
    for _ in $(seq 50); do
        grep -q '^PORT' "$T/vault.log" && break
        sleep 0.1
    done
    port=$(sed -n 's/^PORT //p' "$T/vault.log")

    env -u WAYLAND_DISPLAY -u DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE -u DBUS_SESSION_BUS_ADDRESS \
        HOME="$T/home" XDG_CONFIG_HOME="$T/home/.config" XDG_CACHE_HOME="$T/home/.cache" \
        XDG_RUNTIME_DIR="$T" SPECTRA_SOCKET="$T/s" MOZ_HEADLESS=1 \
        setsid dbus-run-session -- "$webext" run --source-dir "$ext" \
        --firefox "$firefox" --firefox-profile "$T/profile" --profile-create-if-missing \
        --no-reload --no-input --start-url "http://127.0.0.1:$port/" --arg=--headless \
        --pref devtools.console.stdout.content=true --pref devtools.console.stdout.chrome=true \
        >"$T/firefox.log" 2>&1 &
    browser=$!

    ok=1
    for _ in $(seq 90); do
        if ! kill -0 "$vault" 2>/dev/null; then
            ok=0
            break
        fi
        sleep 1
    done
    kill -TERM -- "-$browser" 2>/dev/null || true
    kill "$vault" 2>/dev/null || true
    echo "== page: ${1:-focused later}"
    cat "$T/vault.log"
    if [ $ok = 0 ] && grep -q 'SUBMIT username="alice" password="pw-test"' "$T/vault.log" &&
        grep -q 'FILLED ok=true' "$T/vault.log"; then
        echo "ok: ${1:-focused later}"
    else
        echo "FAILED (logs in $T)"
        tail -30 "$T/firefox.log"
        exit 1
    fi
}

round ""
round autofocus
rm -rf /tmp/spectra-browser-test
echo "BROWSER EXTENSION OK"
