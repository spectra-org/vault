# Spectra Vault

A password manager for Linux that works with your Bitwarden or Vaultwarden account.

![The Passwords app](https://spectra-org.github.io/shots/catppuccin-macchiato/ScenePasswords-filled.webp)

**Not audited.** Read `SECURITY.md` before you rely on it.

## Features

- The Passwords app, a fill hotkey, and a fill bubble at login fields of GTK, Qt, Firefox, Chromium and Electron apps.
- One-time codes, an SSH agent, and passkeys as a virtual USB security key.
- A Firefox/Zen extension.
- Unlocks locally, also offline: master password, PIN, keyring, or a fingerprint after one unlock.
- Secrets stay in the vault's own processes.
- With the [Spectra shell](https://github.com/spectra-org/shell): global shortcuts, locks with the session, and shows only item names while you share your screen.

Not supported: SSO, Key Connector, API-key login, Duo and WebAuthn as second factor.

## Install

```nix
# flake.nix
inputs.spectra-vault.url = "github:spectra-org/vault";

# home-manager
imports = [ inputs.spectra-vault.homeManagerModules.default ];
programs.spectra.vault.enable = true;
programs.spectra.vault.browser.enable = true;   # optional: the browser extension's host

# NixOS, only for passkeys
imports = [ inputs.spectra-vault.nixosModules.default ];
programs.spectra.users = [ "alice" ];
programs.spectra.vault.passkeys.enable = true;   # and the same line in home-manager
```

With the Spectra shell's modules only the `programs.spectra` lines are needed.

## Usage

```sh
spectra-vault login https://vault.example.org you@example.org
spectra-vault app
```

## Configuration

Settings go in `programs.spectra.vault.settings` or `~/.config/spectra/vault.toml`. Every setting: [spectra-org.github.io/apps/vault](https://spectra-org.github.io/apps/vault). Autofill per toolkit, passkeys and how it works: [`docs/details.md`](docs/details.md). The extension: [`browser/README.md`](browser/README.md).

## Development

```sh
nix develop -c cargo test --workspace
nix flake check
```

## License

GPL-3.0-only. Uses Bitwarden's `bitwarden-crypto` crate under its GPL-3.0 option. Shared code comes from the [kit](https://github.com/spectra-org/kit).
