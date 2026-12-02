# programs.spectra.vault.autofill: the session's accessibility, which the vault's autofill reads.
{
    config,
    lib,
    ...
}: let
    cfg = config.programs.spectra.vault.autofill;
in {
    options.programs.spectra.vault.autofill = {
        enable = lib.mkEnableOption ''
            the system side of the vault's autofill (home-manager's
            programs.spectra.vault.autofill): the at-spi2-core service and
            GNOME_ACCESSIBILITY=1 for every session, so apps expose their
            fields'';
        qt = lib.mkEnableOption ''
            QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1 for every session (Qt apps'
            fields; off: Qt password fields were not recognisable so far)'';
    };

    config = lib.mkIf cfg.enable {
        services.gnome.at-spi2-core.enable = true;
        environment.sessionVariables =
            {GNOME_ACCESSIBILITY = "1";}
            // lib.optionalAttrs cfg.qt {QT_LINUX_ACCESSIBILITY_ALWAYS_ON = "1";};
    };
}
