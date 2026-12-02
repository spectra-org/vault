# The vault's system side (nixosModules.spectra-vault): autofill's accessibility, passkeys and their helper.
{
    imports = [
        ./autofill.nix
        ./passkeys.nix
        ./fido.nix
    ];
}
