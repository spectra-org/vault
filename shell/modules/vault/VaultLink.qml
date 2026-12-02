pragma Singleton

import Quickshell
import QtQuick
import "../../core"

// The vault service (105): the shell's own connection to `spectra-vault`
// (ServiceLink). The shell starts the service on first use (`ensure`, as
// MusicLink). Line JSON (docs/protocol.md). Data only, and
// nothing secret: the shell only tells the service about shares and the
// lock, answers the SSH question and asks for a fill.
//   vault:    the last state's VaultInfo (null while not connected)
//   asks:     open SSH questions [{id, key, account, fingerprint, program, host_key}]
//   send(obj), ensure(), connected
//   done(op, note), failed(op, error)
Singleton {
    id: root

    readonly property bool connected: link.connected
    property var vault: null
    property var asks: []

    signal done(string op, string note)
    signal failed(string op, string error)

    function send(obj: var): void {
        link.send(obj);
    }

    function ensure(): void {
        link.start();
    }

    ServiceLink {
        id: link
        app: "vault"
        binEnv: "SPECTRA_VAULT"
        onLost: {
            root.vault = null;
            root.asks = [];
        }
        onMessage: msg => {
            switch (msg.type) {
            case "bye":
                root.vault = null;
                break;
            case "state":
                root.vault = msg.vault ?? null;
                break;
            case "done":
                root.done(msg.op ?? "", msg.note ?? "");
                break;
            case "failed":
                root.failed(msg.op ?? "", msg.error ?? "");
                break;
            case "ssh_ask":
                root.asks = [...root.asks.filter(a => a.id !== msg.id), msg];
                break;
            case "ssh_gone":
                root.asks = root.asks.filter(a => a.id !== msg.id);
                break;
            }
        }
    }
}
