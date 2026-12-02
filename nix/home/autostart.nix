# programs.spectra.vault.autostart: the vault starts with the session (its unit reads it).
{lib, ...}: {
    options.programs.spectra.vault.autostart = lib.mkOption {
        type = lib.types.bool;
        default = true;
        description = ''
            Start the vault with the session, not only on first use: with
            advanced.services.manage its unit is wanted by graphical-session.target, and the
            daemon starts it at its own start (also without systemd). At start it
            waits quietly for the keyring and opens the accounts whose key is kept
            there (`[unlock] keyring`), so the passkey key and the SSH agent
            are there from login. `spectra-vault quit` still stops it until the
            next login or use. false: started on use only.
        '';
    };
}
