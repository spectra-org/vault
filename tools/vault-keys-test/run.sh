#!/usr/bin/env bash
# Runs the Passwords app's keymap and list tests (105 round 3: actions, the text-field
# rule, the cheat sheet, the categories and search) in qs, off-screen and isolated (no Wayland, D-Bus,
# service or daemon).
# nix develop -c tools/vault-keys-test/run.sh
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
qs=${QS:-$(command -v qs || true)}
[ -n "$qs" ] || {
    echo "run.sh: qs not found (run in nix develop or set QS)" >&2
    exit 1
}
rt=$(mktemp -d "${TMPDIR:-/tmp}/spectra-vault-keys.XXXXXX")
trap 'rm -r "$rt"' EXIT
mkdir -p "$rt/cfg/vault" "$rt/cfg/windows"
cp "$here/shell.qml" "$rt/cfg/"
cp "$here/../../shell/modules/vault/keys.js" "$here/../../shell/modules/vault/passwords.js" "$here/../../shell/modules/vault/fillkey.js" "$rt/cfg/vault/"
cp "$here/../../shell/modules/windows/keymap.js" "$rt/cfg/windows/"
log=$(env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$rt" QT_QPA_PLATFORM=offscreen \
    timeout 30 "$qs" -p "$rt/cfg/shell.qml" 2>&1) || true
grep -E "KEYS|ERROR|TypeError|ReferenceError|SyntaxError" <<<"$log" | sed 's/.*KEYS/KEYS/'
grep -q "KEYS OK" <<<"$log"
