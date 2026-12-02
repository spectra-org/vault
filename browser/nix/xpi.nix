# The extension as a Firefox add-on package, in the layout home-manager's
# `programs.firefox.profiles.<p>.extensions.packages` (and zen-browser's)
# install from. The signed XPI from tools/browser-ext/sign.sh
# (browser/signed/spectra-browser-<version>.xpi, committed) when there
# is one for this version; else the newest signed one under its own add-on
# id (release Firefox and Zen refuse unsigned add-ons); else the unsigned build.
{
    lib,
    stdenvNoCC,
    spectra-browser,
}: let
    inherit (spectra-browser) version addonId;
    dir = ../signed;
    signedOf = v: dir + "/spectra-browser-${v}.xpi";
    signedVersions =
        if builtins.pathExists dir
        then
            lib.sort (a: b: lib.versionOlder b a) (lib.concatMap (f: let
                m = builtins.match "spectra-browser-(.*)\\.xpi" f;
            in
                lib.optional (m != null) (lib.head m)) (lib.attrNames (builtins.readDir dir)))
        else [];
    idOf = _: addonId;
    exact = builtins.pathExists (signedOf version);
    pick =
        if exact
        then {
            file = signedOf version;
            id = addonId;
            v = version;
        }
        else if signedVersions != []
        then let
            v = lib.head signedVersions;
        in {
            file = signedOf v;
            id = idOf v;
            inherit v;
        }
        else null;
    hasSigned = pick != null;
    id =
        if hasSigned
        then pick.id
        else addonId;
in
    stdenvNoCC.mkDerivation {
        pname = "spectra-browser-xpi";
        version =
            if hasSigned
            then pick.v
            else version;
        dontUnpack = true;
        installPhase = ''
            dir=$out/share/mozilla/extensions/{ec8030f7-c20a-464f-9b0e-13a3a9e97384}
            mkdir -p $dir
            install -m644 ${
                if hasSigned
                then pick.file
                else "${spectra-browser}/share/spectra-browser/spectra-browser-${version}-unsigned.xpi"
            } $dir/${id}.xpi
        '';
        passthru = {
            addonId = id;
            signed = hasSigned;
            current = exact;
        };
        meta = {
            description = "Spectra's browser extension (${
                if exact
                then "signed"
                else if hasSigned
                then "signed ${pick.v}, older than ${version}: sign ${version} with tools/browser-ext/sign.sh"
                else "unsigned: sign it with tools/browser-ext/sign.sh"
            })";
            license = lib.licenses.gpl3Only;
            mozPermissions = ["nativeMessaging" "<all_urls>"];
        };
    }
