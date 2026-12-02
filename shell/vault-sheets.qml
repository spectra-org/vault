//@ pragma UseQApplication
// The vault's sheets app: `qs -p
// shell/vault-sheets.qml`, started by the vault service
// (spectra-vault) whenever it has a question that takes a secret or a
// decision: unlock (VK1), passkey sign-in (PK1), save a passkey (PN1),
// which login (WL1), SSH (SS1), save a login (SV1); and the accounts window
// (VA1, `spectra-vault accounts`). Its own Quickshell process, so a master
// password or PIN never passes the shell; it quits by itself (30 s without
// a sheet, or right after a sheet a secret was typed in). The shared kit
// (Theme, Look, blocks, motion, the accounts pages, AppWindow) comes from
// the QML kit (spectra-org/kit/qml) through the links in this directory, as for spectra-org/music.
//@ pragma Env QT_QPA_PLATFORMTHEME=gtk3
//@ pragma AppId spectra-vault
//@ pragma ShellId spectra-vault-sheets
import Quickshell
import QtQuick

ShellRoot {
    LazyLoader {
        active: true
        source: "designs/" + (Quickshell.env("SPECTRA_DESIGN") || "minimal") + "/VaultSheetsMain.qml"
    }
}
