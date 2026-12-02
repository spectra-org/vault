#!/bin/sh
# Signs the browser extension on addons.mozilla.org as an unlisted
# (self-distributed) add-on and puts the signed XPI where the Nix package
# looks for it: browser/signed/spectra-browser-<version>.xpi (commit
# it). Needs your AMO API key (one-time setup: browser/README.md) in
# the environment, never in the repo:
#   WEB_EXT_API_KEY     the JWT issuer ("user:12345:67")
#   WEB_EXT_API_SECRET  the JWT secret
# or AMO_KEY_COMMAND printing "<issuer> <secret>" (e.g. a password-manager
# CLI). Bump "version" in browser/extension/manifest.json first: AMO
# signs each version once.
# Run from the repo: nix develop -c tools/browser-ext/sign.sh
set -eu
cd "$(dirname "$0")/../.."
if [ -z "${WEB_EXT_API_KEY:-}" ] && [ -n "${AMO_KEY_COMMAND:-}" ]; then
    set -- $(sh -c "$AMO_KEY_COMMAND")
    WEB_EXT_API_KEY=$1
    WEB_EXT_API_SECRET=$2
fi
: "${WEB_EXT_API_KEY:?set WEB_EXT_API_KEY and WEB_EXT_API_SECRET (or AMO_KEY_COMMAND)}"
: "${WEB_EXT_API_SECRET:?set WEB_EXT_API_SECRET}"
export WEB_EXT_API_KEY WEB_EXT_API_SECRET

version=$(sed -n 's/^ *"version": *"\([^"]*\)".*/\1/p' browser/extension/manifest.json)
out=browser/signed
target="$out/spectra-browser-$version.xpi"
if [ -e "$target" ]; then
    echo "$target exists: bump the version in browser/extension/manifest.json first" >&2
    exit 1
fi
work=$(mktemp -d)
web-ext sign --source-dir browser/extension --artifacts-dir "$work" \
    --channel unlisted --approval-timeout 900000
mkdir -p "$out"
signed=$(ls "$work"/*.xpi)
cp "$signed" "$target"
rm -f "$work"/*.xpi
rmdir "$work"
echo "signed: $target (git add it; home-manager's programs.spectra.vault.browser.extension uses it)"
