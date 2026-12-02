# programs.spectra.vault.passkeys: the vault's passkeys through the helper (./fido.nix), for programs.spectra.users.
{
    config,
    lib,
    ...
}: let
    top = config.programs.spectra;
in {
    imports = [
        ./fido.nix
        ((import ../sources.nix).kit + "/nix/modules/nixos/common.nix")
    ];

    options.programs.spectra.vault.passkeys.enable = lib.mkEnableOption ''
        the vault's passkeys: the spectra-fido-helper system service,
        which alone opens /dev/uhid and gives each user in
        `programs.spectra.users` one virtual FIDO key (sets
        services.spectra-vault-fido). Then home-manager's
        `programs.spectra.vault.passkeys.enable`'';

    config = lib.mkIf top.vault.passkeys.enable {
        services.spectra-vault-fido = {
            enable = true;
            users = top.users;
        };
    };
}
