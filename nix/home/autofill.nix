# programs.spectra.vault.autofill: the vault's autofill and the session pieces it needs.
{
    config,
    lib,
    options,
    pkgs,
    ...
}: let
    cfg = config.programs.spectra.vault;
    a = cfg.autofill;
    flag = "--force-renderer-accessibility";

    # The main program with the flag, and the package's .desktop entries pointing
    # at it; installed with hiPrio over the package, which keeps its icons and
    # other programs.
    wrap = pkg:
        (pkgs.callPackage ((import ../sources.nix).kit + "/nix/modules/lib/wrap-desktop.nix") {}).wrap {
            inherit pkg;
            suffix = "spectra-a11y";
            programs = [(baseNameOf (lib.getExe pkg))];
            wrapper = ''makeWrapper "$b" "$dst" --add-flags ${flag}'';
        };
in {
    options.programs.spectra.vault.autofill = {
        enable = lib.mkEnableOption ''
            the vault's autofill (`[autofill] enable` in vault.toml): logins offered
            at the focused login field. It needs the session's accessibility on,
            so every app exposes its fields over the accessibility bus; off,
            nothing of it runs. Also sets GNOME_ACCESSIBILITY=1 (GTK3, Firefox,
            Zen) for the session and wraps `packages`; NixOS: also
            `programs.spectra.vault.autofill.enable` (the at-spi2-core service)'';

        qt = lib.mkEnableOption ''
            QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1 for the session, so Qt apps expose
            their fields too (off: Qt password fields were not recognisable in the
            probes so far)'';

        trigger = lib.mkOption {
            type = lib.types.enum ["focus" "key"];
            default = "focus";
            description = ''
                `focus`: the vault follows the keyboard focus and shows the bubble at
                a login field. `key`: nothing is watched; the field is asked for only
                when spectra:passwords_fill is pressed (the session's accessibility
                stays on all the same: apps expose their fields only when it is on
                as they start). `programs.spectra.hyprland` writes a
                spectra:passwords_fill bind with `release = true` itself, so
                the fill happens on the key's release, after its modifiers are up.'';
        };

        qutebrowser = lib.mkEnableOption ''
            the qutebrowser bridge: a small hook sourced at the end of config.py
            (`programs.qutebrowser`) that tells the vault the origin
            (scheme, host, port; never a path, title or history) of the focused
            qutebrowser window's page, which its accessibility tree does not say,
            so the bubble offers that site's logins. It keeps one file per
            qutebrowser process in $XDG_RUNTIME_DIR/spectra-vault/qutebrowser,
            only while a window of it has the focus. Without it qutebrowser's
            bubble offers "Other logins…" only and fills are typed. The hook fills by the DOM
            (a socket beside that file, user only; only the focused page's origin),
            where typing would meet qutebrowser's modes. Needs `qt`'';

        packages = lib.mkOption {
            type = lib.types.listOf lib.types.package;
            default = [];
            example = lib.literalExpression "[ pkgs.chromium pkgs.brave pkgs.teams-for-linux pkgs.signal-desktop ]";
            description = ''
                Chromium-based browsers (chromium, ungoogled-chromium, brave,
                vivaldi, google-chrome) and Electron apps, installed with
                `${flag}` on their main program (`meta.mainProgram`) and
                in their .desktop entries: without it they expose no fields.
                Firefox and Zen need nothing beyond GNOME_ACCESSIBILITY=1. For a
                module that calls `.override` on the package it is given (nixcord's
                vesktop), give it `autofill.wrap pkgs.vesktop` instead of
                listing it here.'';
        };

        wrap = lib.mkOption {
            type = lib.types.functionTo lib.types.package;
            readOnly = true;
            default = pkg:
                if cfg.enable && a.enable
                then wrap pkg
                else pkg;
            defaultText = lib.literalMD "a function adding `${flag}` to a package";
            description = ''
                Wraps a package's main program and its .desktop entries with
                `${flag}`, like `packages` does, for apps you wrap yourself
                (it composes: `autofill.wrap (theming.signal.withLoader
                pkgs.signal-desktop)`). Returns the package unchanged while
                autofill is off.'';
        };

        wrapped = lib.mkOption {
            type = lib.types.listOf lib.types.package;
            readOnly = true;
            default = map wrap a.packages;
            defaultText = lib.literalMD "the wrappers of `packages`";
            description = "The wrappers installed for `packages`.";
        };
    };

    config = lib.mkIf (cfg.enable && a.enable) (let
        vars = {GNOME_ACCESSIBILITY = "1";} // lib.optionalAttrs a.qt {QT_LINUX_ACCESSIBILITY_ALWAYS_ON = "1";};
    in
        lib.mkMerge [
            {
                programs.spectra.vault.settings.autofill = {
                    enable = lib.mkDefault true;
                    trigger = lib.mkDefault a.trigger;
                };
                home.sessionVariables = vars;
                systemd.user.sessionVariables = vars;
                home.packages = a.packages ++ map lib.hiPrio a.wrapped;
            }
            (lib.optionalAttrs (options ? programs.qutebrowser.extraConfig) {
                programs.qutebrowser.extraConfig =
                    lib.mkIf (a.qutebrowser && config.programs.qutebrowser.enable)
                    (lib.mkAfter ''config.source("${../../hooks/qutebrowser.py}")'');
            })
        ]);
}
