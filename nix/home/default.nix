# programs.spectra.vault: the password vault, its autostart and autofill, with or without the shell.
{
    imports = [
        (import ((import ../sources.nix).kit + "/nix/modules/lib/app.nix") {
            name = "vault";
            file = "vault.toml";
            package = ../package.nix;
            options = ../options/generated/vault.nix;
            quickshell = true;
            example = ''{ clipboard.clear_s = 20; ssh.enable = true; }'';
            what = ''
                the password vault: spectra-vault (service, CLI, the sheets
                app) and the Passwords app ("Spectra Passwords" in the launcher,
                `spectra-vault app`, the global spectra:passwords); with no account
                the app opens on Add account. Passkeys
                also need `passkeys.enable` here and on NixOS. The
                SSH agent (`settings.ssh.enable`) never sets SSH_AUTH_SOCK itself:
                point it at the agent with home.sessionVariables.SSH_AUTH_SOCK =
                "$XDG_RUNTIME_DIR/spectra-vault/ssh-agent.sock"'';
            # No reload: a switch restarts it once (vault-client never replaces a
            # service by build).
            unit = cfg: {
                description = "Spectra Vault service (accounts, SSH agent, passkeys)";
                exec = "${cfg.package}/bin/spectra-vault serve";
                atLogin = cfg.autostart;
            };
        })
        ./autostart.nix
        ./autofill.nix
        ./passkeys.nix
    ];
}
