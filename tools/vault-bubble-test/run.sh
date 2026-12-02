#!/usr/bin/env bash
# Probes the autofill bubble's row handlers and "Other logins…" in place
# (105) in qs, off-screen and isolated (no Wayland, D-Bus, service or
# daemon). nix develop -c tools/vault-bubble-test/run.sh
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
qs=${QS:-$(command -v qs || true)}
[ -n "$qs" ] || {
    echo "run.sh: qs not found (run in nix develop or set QS)" >&2
    exit 1
}
rt=$(mktemp -d "${TMPDIR:-/tmp}/spectra-vault-bubble.XXXXXX")
trap 'rm -r "$rt"' EXIT
log=$(env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$rt" XDG_STATE_HOME="$rt/state" \
    SPECTRA_SOCKET="$rt/no-daemon.sock" QT_QPA_PLATFORM=offscreen \
    timeout 30 "$qs" -p "$here/shell.qml" 2>&1) || true
grep -E "BUBBLE|ERROR|TypeError|ReferenceError|SyntaxError" <<<"$log" | sed 's/.*BUBBLE/BUBBLE/'
grep -q "BUBBLE OK" <<<"$log"
