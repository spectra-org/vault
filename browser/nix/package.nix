# spectra-browser: the browser extension's native-messaging host
# (`spectra-browser-host`) with its manifest for Firefox-family browsers in
# lib/mozilla/native-messaging-hosts (what programs.firefox/zen-browser
# .nativeMessagingHosts link), and the unsigned extension as an XPI in
# share/spectra-browser (for web-ext and signing; release Firefox and Zen
# install only signed ones: see browser/README.md).
{
    lib,
    stdenvNoCC,
    zip,
    callPackage,
    spectra-workspace ? callPackage ../../nix/workspace.nix {},
}: let
    manifest = lib.importJSON ../extension/manifest.json;
    id = manifest.browser_specific_settings.gecko.id;
in
    stdenvNoCC.mkDerivation {
        pname = "spectra-browser";
        inherit (manifest) version;

        src = lib.fileset.toSource {
            root = ../extension;
            fileset = ../extension;
        };

        nativeBuildInputs = [zip];
        dontConfigure = true;
        dontBuild = true;

        installPhase = ''
            runHook preInstall
            install -Dm755 ${spectra-workspace}/bin/spectra-browser-host $out/bin/spectra-browser-host
            mkdir -p $out/lib/mozilla/native-messaging-hosts $out/share/spectra-browser
            cat > $out/lib/mozilla/native-messaging-hosts/spectra_browser.json <<EOF
            {
              "name": "spectra_browser",
              "description": "Spectra: the browser extension's link to spectra-vault",
              "path": "$out/bin/spectra-browser-host",
              "type": "stdio",
              "allowed_extensions": ["${id}"]
            }
            EOF
            zip -qr -X $out/share/spectra-browser/spectra-browser-$version-unsigned.xpi .
            runHook postInstall
        '';

        passthru = {
            inherit spectra-workspace;
            addonId = id;
        };

        meta = {
            description = "Spectra's browser extension host (fills and saves logins through spectra-vault) and the unsigned extension";
            license = lib.licenses.gpl3Only;
            mainProgram = "spectra-browser-host";
        };
    }
