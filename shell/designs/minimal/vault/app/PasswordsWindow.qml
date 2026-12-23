import Quickshell
import QtQuick
import "../../../../modules/vault"
import "../.."
import "."
import "../../../../core"

// The Passwords app's window: AppWindow titled "Spectra
// Passwords" (class spectra-vault, the app's own app id) with the content.
// Float opens it at PasswordsLook.floatSize, at most floatShare of the
// monitor. spectra:passwords (or `qs ipc call passwords toggle`) while it
// is open: focused, it closes; else it comes to the current workspace and
// takes the focus. Esc never closes it. Closing hides it with `[window]
// close = "hide"` and it opens again the way it was left (AppWindow memory:
// vault/window.json in the state dir).
//   screen: the screen it opens on (sizes it)
AppWindow {
    id: win

    title: "Spectra Passwords"
    mode: PasswordsApp.windowMode
    memory: Paths.stateDir + "/vault/window.json"
    decorations: PasswordsApp.decorations
    escCloses: false
    preferred: Qt.size(Math.round(Math.min(PasswordsLook.floatSize.w, (screen?.width ?? PasswordsLook.floatSize.w) * PasswordsLook.floatShare)), Math.round(Math.min(PasswordsLook.floatSize.h, (screen?.height ?? PasswordsLook.floatSize.h) * PasswordsLook.floatShare)))
    minimum: Qt.size(PasswordsLook.windowMin.w, PasswordsLook.windowMin.h)
    onCloseRequested: PasswordsApp.close()

    Connections {
        target: PasswordsApp

        function onWindowRaise() {
            win.hypr.raise();
        }
        function onWindowToggle() {
            if (win.hypr.focused || !win.hypr.found)
                PasswordsApp.close();
            else
                win.hypr.raise();
        }
    }

    PasswordsContent {
        anchors.fill: parent
        focus: true
    }
}
