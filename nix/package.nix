# spectra-vault: the password vault's service and CLI (Bitwarden and
# Vaultwarden accounts, TOTP, SSH agent, passkeys) and the Passwords app
# (`spectra-vault app`, the "Spectra Passwords" desktop entry,
# `qs -p share/spectra-vault/shell/vault-app.qml`). Its QML packages ship inside
# Spectra's shell; its own sheets app (unlock, passkeys, which
# login, SSH; `qs -p share/spectra-vault/shell/
# vault-sheets.qml`, started by the service) ships here with the kit it
# links to (links dereferenced) and qs. wl-clipboard (copy, clear) and wtype
# (typing, off by default) ship with it; hyprctl comes from the session's
# Hyprland. withTestTools adds the test-only examples vw_register and
# sheets_answerer (the vault-passkeys VM check uses them).
{
    lib,
    stdenvNoCC,
    makeWrapper,
    wl-clipboard,
    wtype,
    quickshell,
    callPackage,
    makeDesktopItem,
    copyDesktopItems,
    withTestTools ? false,
    # The binaries, built once for every package.
    spectra-workspace ? callPackage ./workspace.nix {},
    spectra-qml-kit ? callPackage ((import ./sources.nix).kit + "/qml/nix/package.nix") {},
}:
stdenvNoCC.mkDerivation {
    pname = "spectra-vault";
    version = (lib.importTOML ../crates/vault-service/Cargo.toml).package.version;

    # The sheets app, the kit it links to and the icon.
    src = lib.fileset.toSource {
        root = ./..;
        fileset = lib.fileset.unions [
            ../shell
            ../links.txt
            ./spectra-vault.svg
        ];
    };

    nativeBuildInputs = [makeWrapper copyDesktopItems];

    # The Passwords app in the launcher's app list.
    desktopItems = [
        (makeDesktopItem {
            name = "spectra-vault";
            desktopName = "Spectra Passwords";
            genericName = "Password manager";
            comment = "Your Bitwarden and Vaultwarden passwords, passkeys and codes";
            exec = "spectra-vault app";
            icon = "spectra-vault";
            categories = ["Utility" "Security"];
            keywords = ["password" "vault" "bitwarden" "passkey" "totp"];
            startupWMClass = "spectra-vault";
        })
    ];
    dontWrapQtApps = true;
    dontConfigure = true;
    dontBuild = true;

    installPhase =
        ''
            runHook preInstall
            install -Dm755 ${spectra-workspace}/bin/spectra-vault $out/bin/spectra-vault
            mkdir -p $out/share/spectra-vault
            # The sheets app and the kit it links to (core, blocks, motion, Look,
            # the accounts pages, AppWindow, fonts) as files.
            ${spectra-qml-kit.linkIn} shell
            cp -rL shell $out/share/spectra-vault/shell
            chmod -R u+w $out/share/spectra-vault/shell
            # The kit files came in (linkIn skips a tree without links.txt).
            test -f $out/share/spectra-vault/shell/designs/minimal/AppWindow.qml
            install -Dm644 nix/spectra-vault.svg $out/share/icons/hicolor/scalable/apps/spectra-vault.svg
            wrapProgram $out/bin/spectra-vault \
              --set-default SPECTRA_VAULT $out/bin/spectra-vault \
              --set-default SPECTRA_QS ${quickshell}/bin/qs \
              --set-default SPECTRA_VAULT_SHELL $out/share/spectra-vault/shell \
              --prefix PATH : ${lib.makeBinPath [wl-clipboard wtype]}
        ''
        + lib.optionalString withTestTools ''
            for e in vw_register sheets_answerer; do
              install -Dm755 ${spectra-workspace.examples}/bin/$e $out/bin/$e
            done
        ''
        + ''
            runHook postInstall
        '';

    passthru = {inherit spectra-workspace;};

    meta = {
        description = "Spectra Passwords: a Bitwarden-compatible password app, vault service (TOTP, SSH agent, passkeys) and CLI";
        license = lib.licenses.gpl3Only;
        mainProgram = "spectra-vault";
    };
}
