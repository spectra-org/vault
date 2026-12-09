# Spectra Vault

A password manager for Linux that works with your Bitwarden or Vaultwarden account: the Passwords app, a fill hotkey, a bubble at login fields of other apps, one-time codes, an SSH agent, passkeys as a virtual security key, and a Firefox/Zen extension. Secrets stay in the vault's own processes.

![The Passwords app](https://spectra-org.github.io/shots/catppuccin-macchiato/ScenePasswords-filled.webp)

**The vault has not been audited.** Read `SECURITY.md` before you rely on it.

It works on its own. With the [Spectra shell](https://github.com/spectra-org/shell) it also gets global shortcuts, locks when the session locks, and shows only item names while you share your screen.

| What | Supported | Not supported |
| --- | --- | --- |
| Servers | Bitwarden (US, EU), self-hosted Bitwarden or Vaultwarden, over https | SSO, Key Connector, API-key login |
| Second factor | TOTP, email code, new-device code | Duo, WebAuthn |
| Bubble at login fields | GTK 3/4, Qt 6, Firefox, Zen, Chromium and Electron apps, qutebrowser | terminals |
| Passkeys | any browser or app that takes a USB security key | phone (hybrid), PIN on the key, U2F |

Unlocking is local, also offline: master password, a PIN, or the keyring; optionally a finger (fprintd) after one unlock with the master password or PIN (`[unlock.fingerprint]`). The master password is never read from a file.

## Install

```nix
# flake.nix
inputs.spectra-vault.url = "github:spectra-org/vault";

# home-manager
imports = [ inputs.spectra-vault.homeManagerModules.default ];
programs.spectra.vault.enable = true;
programs.spectra.vault.browser.enable = true;  # optional: the Firefox/Zen extension's host
programs.spectra.vault.passkeys.enable = true;  # optional, with the NixOS part below

# NixOS, only for passkeys (a root helper owns /dev/uhid)
imports = [ inputs.spectra-vault.nixosModules.default ];
programs.spectra.users = [ "alice" ];
programs.spectra.vault.passkeys.enable = true;
```

The Spectra shell's modules include this app, so with them only the `programs.spectra.…` lines are needed. Then:

```sh
spectra-vault login https://vault.example.org you@example.org
spectra-vault app
```

Settings go under `programs.spectra.vault.settings` or in `~/.config/spectra/vault.toml`. Every setting: https://spectra-org.github.io/apps/vault. Autofill per toolkit, passkeys, the sheets and how the vault works inside: `docs/details.md`; the extension: `browser/README.md`.

## Licence

GPL-3.0-only (`LICENSE`). It uses Bitwarden's `bitwarden-crypto` crate under its GPL-3.0 option. Shared code comes from the [kit](https://github.com/spectra-org/kit).
