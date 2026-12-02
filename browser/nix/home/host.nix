# programs.spectra.vault.browser: the browser extension's native-messaging host for
# Firefox-family browsers (Zen, Firefox), so the extension reaches spectra-vault.
{
    config,
    options,
    lib,
    pkgs,
    ...
}: let
    cfg = config.programs.spectra.vault.browser;
    hasZen = options ? programs && options.programs ? zen-browser;
    hasFirefox = options ? programs && options.programs ? firefox;
    refresh = pkgs.callPackage ../refresh-addon-state.nix {};
    # The id the installed XPI carries (an older signed one may keep the old id).
    inherit (cfg.extension) addonId;
    zenOn = config.programs.zen-browser.enable or false;
    firefoxOn = config.programs.firefox.enable or false;
in {
    options.programs.spectra.vault.browser = {
        enable = lib.mkEnableOption ''
            the Spectra browser extension's host (`spectra-browser-host`): the
            extension reports login fields, fills by DOM and offers to save
            sign-ins, all through spectra-vault (programs.spectra.vault). Registers
            the native-messaging host with zen-browser's or firefox's
            home-manager module when one is on, else in ~/.mozilla. The
            extension itself is `extension` (install it per profile)'';

        package = lib.mkOption {
            type = lib.types.package;
            default = pkgs.callPackage ../package.nix {};
            defaultText = lib.literalExpression "pkgs.callPackage ./browser/nix/package.nix { }";
            description = "The host package (binary and native-messaging manifest).";
        };

        refreshProfiles = {
            enable = lib.mkOption {
                type = lib.types.bool;
                default = true;
                description = ''
                    After an update that changes the extension's xpi, delete
                    `addonStartup.json.lz4` in the profiles that link it, so Zen/Firefox
                    rescans: they compare the xpi's mtime, which is 1 for every store
                    file, and would keep the old version. Restart the browser after the
                    switch. A no-op when the xpi is unchanged.
                '';
            };
            roots = lib.mkOption {
                type = lib.types.listOf lib.types.str;
                default = [
                    "${config.xdg.configHome}/zen"
                    "${config.home.homeDirectory}/.zen"
                    "${config.home.homeDirectory}/.mozilla/firefox"
                ];
                defaultText = lib.literalExpression "[ ~/.config/zen ~/.zen ~/.mozilla/firefox ]";
                description = "Folders that hold browser profiles.";
            };
        };

        extension = lib.mkOption {
            type = lib.types.package;
            default = pkgs.callPackage ../xpi.nix {spectra-browser = cfg.package;};
            defaultText = lib.literalExpression "the signed XPI (browser/signed), else the unsigned one";
            readOnly = true;
            description = ''
                The extension as an add-on package, for your browser profiles:
                `programs.zen-browser.profiles.<p>.extensions.packages = [ config.programs.spectra.vault.browser.extension ];`
                (or `programs.firefox.profiles…`). Release Firefox and Zen load only a
                signed one: run tools/browser-ext/sign.sh once per version
                (browser/README.md).
            '';
        };
    };

    config = lib.mkIf cfg.enable (lib.mkMerge [
        (lib.optionalAttrs hasZen {
            programs.zen-browser.nativeMessagingHosts = lib.mkIf zenOn [cfg.package];
        })
        (lib.optionalAttrs hasFirefox {
            programs.firefox.nativeMessagingHosts = lib.mkIf firefoxOn [cfg.package];
        })
        (lib.mkIf cfg.refreshProfiles.enable {
            home.activation.spectraBrowserRefresh = config.lib.dag.entryAfter ["linkGeneration"] ''
                run ${refresh} "${config.xdg.stateHome}/spectra/browser-xpi" ${addonId} ${lib.escapeShellArgs cfg.refreshProfiles.roots}
            '';
        })
        {
            home.file.".mozilla/native-messaging-hosts/spectra_browser.json" = lib.mkIf (!zenOn && !firefoxOn) {
                source = "${cfg.package}/lib/mozilla/native-messaging-hosts/spectra_browser.json";
            };
        }
    ]);
}
