import Quickshell
import QtQuick
import "../../core"
import "../../modules/vault"
import "vault/app"

// The Passwords app process's design root (shell/
// vault-app.qml): the vault in its app window (PasswordsWindow). First
// makes sure it is the only app (PasswordsApp.link.claim(): an older one is
// raised and this one quits). Closing the window hides it with `[window]
// close = "hide"` (the default): the window and its state stay, so opening
// it again is instant; with "quit" it ends the process. `vaultapp quit`
// (`spectra-vault app quit`) always ends it. The vault service is started
// when none answers (SheetsLink, client "app").
Scope {
    id: root

    property bool mine: false
    property bool wasOpen: false

    Connections {
        target: PasswordsApp.link
        function onClaimed() {
            root.mine = true;
        }
    }

    readonly property bool open: PasswordsApp.openOn !== ""
    // Made on the first open, then kept (hidden while closed).
    property bool made: false
    property string lastOn: ""

    LazyLoader {
        active: root.mine && root.made
        PasswordsWindow {
            open: root.open
            screen: Quickshell.screens.find(s => s.name === root.lastOn) ?? Quickshell.screens[0]
        }
    }

    onOpenChanged: {
        if (open) {
            wasOpen = true;
            lastOn = PasswordsApp.openOn;
            made = true;
        } else if (wasOpen && PasswordsApp.closeMode === "quit")
            Qt.callLater(Qt.quit);
    }
    // The service: started when none answers, tried again each 2 s.
    Timer {
        interval: 2000
        repeat: true
        running: root.mine && !SheetsLink.connected
        triggeredOnStart: true
        onTriggered: SheetsLink.ensure()
    }
    Component.onCompleted: {
        wasOpen = open;
        made = open;
        lastOn = PasswordsApp.openOn;
        PasswordsApp.link.claim();
    }
}
