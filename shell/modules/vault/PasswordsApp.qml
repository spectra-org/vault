pragma Singleton
pragma ComponentBehavior: Bound

import Quickshell.Io
import QtQuick
import "../windows"
import "."

// The Passwords app's window: its own Quickshell process like music and
// calendar (`qs -p shell/vault-app.qml`, AppLink name "vault",
// shell id spectra-vault); AppWindowState does open/close/toggle. Data
// only. In the shell: the global spectra:passwords and `qs ipc call
// passwords toggle|open|close`. In the app: IPC target `vaultapp` (also
// `quit`, and `accounts`: the accounts page). Closing hides it with
// `[window] close = "hide"` (default) or ends the app ("quit").
//   page:       "" (the passwords) | "accounts"
//   searchAsked: bumped when the search should take the keyboard (the
//              fill key's `fallback = "passwords"`)
AppWindowState {
    id: root

    name: "vault"
    shortcut: "passwords"
    description: "Toggle the Passwords app"
    conf: (app ? SheetsLink.vault?.window : null) ?? ({})

    property string page: ""
    property int searchAsked: 0

    function accounts(): void {
        page = "accounts";
        open();
    }

    Connections {
        target: root.app ? SheetsLink : null
        enabled: root.app
        function onAccountsOpen(): void {
            root.accounts();
        }
        function onSearchOpen(): void {
            root.page = "";
            root.open();
            root.searchAsked++;
        }
    }

    IpcHandler {
        target: root.ipcTarget

        function toggle(): void {
            root.toggle();
        }
        function open(): void {
            root.open();
        }
        function close(): void {
            root.close();
        }
        function accounts(): void {
            if (root.app)
                root.accounts();
        }
        function quit(): void {
            root.quit();
        }
    }
}
