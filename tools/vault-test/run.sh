#!/usr/bin/env bash
# The vault's live tests (105): the Bitwarden adapter and the service against
# a throwaway Vaultwarden on 127.0.0.1 (temp data dir, made-up accounts; the
# tests start and stop it themselves), in tools/sandbox (no network but
# loopback; nothing outlives it). Never the user's Bitwarden.
#   nix develop -c tools/vault-test/run.sh [cargo test filter]
set -euo pipefail
cd "$(dirname "$0")/../.."
. tools/lib/sandbox.sh
if [ "${SPECTRA_SANDBOX:-}" != 1 ]; then
    SPECTRA_TEST_VAULTWARDEN=$(nix shell --inputs-from . nixpkgs#vaultwarden -c sh -c 'command -v vaultwarden')
    export SPECTRA_TEST_VAULTWARDEN
    sandbox_reexec tools/vault-test/run.sh "$@"
fi
exec cargo test -p spectra-vault "${@:-live}" -- --nocapture
