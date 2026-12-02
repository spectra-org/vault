.pragma library

// The fill keys (spectra:passwords_fill, spectra:vault_fill) act on the
// key's release, never its press: a fill typed while SUPER+SHIFT is still
// down turns into Hyprland binds. A plain bind delivers press then
// release; a `{ release = true }` bind only the release. Either way one
// key press fills once. No release after a press (`timeout`, the caller's
// timer at `fallbackMs`): fills anyway; the service still waits for the
// modifiers. Pure functions: tools/vault-keys-test runs them.

const fallbackMs = 1500;
// A second release this soon after a fill is the same key press.
const dedupeMs = 400;

function initial() {
    return {
        armed: false,
        firedAt: -1e12
    };
}

// -> { state, fire, arm } (arm: start the fallback timer).
function press(s, now) {
    return {
        state: {
            armed: true,
            firedAt: s.firedAt
        },
        fire: false,
        arm: true
    };
}

function release(s, now) {
    const fire = now - s.firedAt >= dedupeMs;
    return {
        state: {
            armed: false,
            firedAt: fire ? now : s.firedAt
        },
        fire: fire,
        arm: false
    };
}

function timeout(s, now) {
    if (!s.armed)
        return {
            state: s,
            fire: false,
            arm: false
        };
    return release(s, now);
}
