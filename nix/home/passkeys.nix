# programs.spectra.vault.passkeys: one switch for the vault's passkeys (`[passkeys] enable` in vault.toml).
{
    config,
    lib,
    ...
}: {
    options.programs.spectra.vault.passkeys.enable = lib.mkEnableOption ''
        the vault's passkeys (`[passkeys] enable = true` in vault.toml). Also
        needs the NixOS side (`programs.spectra.vault.passkeys.enable` and
        `programs.spectra.users`): the helper that gives each user one virtual
        FIDO key'';

    config = lib.mkIf config.programs.spectra.vault.passkeys.enable {
        programs.spectra.vault.settings.passkeys.enable = lib.mkDefault true;
    };
}
