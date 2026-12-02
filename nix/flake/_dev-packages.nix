pkgs:
with pkgs; [
    socat
    dbus
    xvfb
    wl-clipboard
    nodejs # node --test browser/tests (the browser extension)
    web-ext # tools/browser-ext: run, sign
    coreutils
]
