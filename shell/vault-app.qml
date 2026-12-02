//@ pragma UseQApplication
// The Passwords app: `qs -p
// shell/vault-app.qml`, started by `spectra-vault app`, the
// launcher entry "Spectra Passwords" (spectra-vault.desktop) or Spectra's
// spectra:passwords. Its own Quickshell process like music and calendar: a
// shell restart or crash never closes it, and it needs no Spectra: it talks
// to the vault service (spectra-vault, client "app") and starts it when none
// answers. Unlocking asks with the vault's own sheet (VK1, the sheets app),
// so a master password typed to unlock never passes this process either;
// the accounts page (adding an account) does take one, as the sheets app
// did. The shared kit comes from the QML kit (spectra-org/kit/qml) through the links in this
// directory. Its own app id "spectra-vault" (the Hyprland class, matching
// spectra-vault.desktop), its own shell id, and SPECTRA_VAULT_APP tells the
// vault module it is the app.
//@ pragma Env QT_QPA_PLATFORMTHEME=gtk3
//@ pragma Env SPECTRA_VAULT_APP=1
//@ pragma AppId spectra-vault
//@ pragma ShellId spectra-vault
import Quickshell
import QtQuick

ShellRoot {
    LazyLoader {
        active: true
        source: "designs/" + (Quickshell.env("SPECTRA_DESIGN") || "minimal") + "/VaultAppMain.qml"
    }
}
