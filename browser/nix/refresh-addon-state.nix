# Firefox decides whether a profile add-on changed by the xpi's mtime alone, and
# every Nix store file has mtime 1: after a version bump the browser keeps the old
# add-on in addonStartup.json.lz4. This drops that one file in each profile whose
# xpi link points somewhere new since the last run (recorded in a state dir), so
# the next start rescans. Other add-ons' state (extensions.json) is not touched.
# Usage: refresh-addon-state STATEDIR ADDONID ROOT... (ROOT holds the profiles)
{writeShellScript}:
writeShellScript "spectra-browser-refresh-addon-state" ''
    set -eu
    state=$1 id=$2
    shift 2
    mkdir -p "$state"
    for root in "$@"; do
      for profile in "$root"/*/; do
        profile=''${profile%/}
        link=$profile/extensions/$id.xpi
        [ -e "$link" ] || continue
        target=$(readlink -f "$link")
        rec=$state/$(printf %s "$profile" | sha256sum | cut -c1-16)
        if [ "$(cat "$rec" 2>/dev/null || true)" = "$target" ]; then continue; fi
        rm -f "$profile/addonStartup.json.lz4"
        printf %s "$target" > "$rec"
        echo "spectra browser: $id changed, rescan add-ons in $profile"
      done
    done
''
