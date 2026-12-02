# spectra-fido-helper: the vault's privileged half for passkeys,
# a root system service owning /dev/uhid that gives each user one virtual
# FIDO HID device. Run it via the NixOS module nixos/fido.nix.
# withFakeKey adds the test-only `fake_key` example (the VM check uses it).
{
    lib,
    stdenvNoCC,
    callPackage,
    withFakeKey ? false,
    # The binaries, built once for every package.
    spectra-workspace ? callPackage ./workspace.nix {},
}:
stdenvNoCC.mkDerivation {
    pname = "spectra-fido-helper";
    version = (lib.importTOML ../crates/fido-helper/Cargo.toml).package.version;

    dontUnpack = true;
    dontConfigure = true;
    dontBuild = true;

    installPhase =
        ''
            runHook preInstall
            install -Dm755 ${spectra-workspace}/bin/spectra-fido-helper $out/bin/spectra-fido-helper
        ''
        + lib.optionalString withFakeKey ''
            install -Dm755 ${spectra-workspace.examples}/bin/fake_key $out/bin/fake_key
        ''
        + ''
            runHook postInstall
        '';

    passthru = {inherit spectra-workspace;};

    meta = {
        description = "Spectra Vault's passkey helper: one virtual FIDO HID device per user over /dev/uhid";
        license = lib.licenses.gpl3Only;
        platforms = lib.platforms.linux;
        mainProgram = "spectra-fido-helper";
    };
}
