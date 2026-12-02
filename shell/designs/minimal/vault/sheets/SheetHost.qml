import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// One sheet by its kind: unlock (VK1), passkey (PK1),
// passkey_save (PN1), which_login (WL1), ssh (SS1). A new sheet id makes
// a new one (an error for the same id keeps it and shakes it).
//   sheet: the service's `sheet` message; vault: its state
//   busy:  the answer is on its way
//   answered(a): the answer's fields (ok, choice, secret, method, remember)
FocusScope {
    id: root

    property var sheet: null
    property var vault: null
    property bool busy: false

    signal answered(var a)

    width: loader.item?.width ?? 0
    height: loader.item?.height ?? 0

    readonly property var files: ({
            unlock: "UnlockSheet.qml",
            passkey: "PasskeySheet.qml",
            passkey_save: "PasskeySaveSheet.qml",
            which_login: "WhichLoginSheet.qml",
            ssh: "SshSheet.qml"
        })
    // Changes only with a new id (or kind), so the sheet keeps what is typed.
    readonly property string key: sheet ? sheet.id + ":" + sheet.kind : ""
    onKeyChanged: load()
    Component.onCompleted: load()
    function load(): void {
        const f = sheet ? files[sheet.kind] : undefined;
        if (!f) {
            if (sheet)
                console.warn("vault sheets: unknown sheet kind " + sheet.kind);
            loader.source = "";
            return;
        }
        loader.setSource(f, {
            sheet: root.sheet,
            vault: root.vault,
            busy: root.busy
        });
    }

    Loader {
        id: loader
        focus: true
        onLoaded: item.forceActiveFocus()
    }
    Binding {
        target: loader.item
        property: "sheet"
        value: root.sheet
        when: loader.item !== null
    }
    Binding {
        target: loader.item
        property: "vault"
        value: root.vault
        when: loader.item !== null
    }
    Binding {
        target: loader.item
        property: "busy"
        value: root.busy
        when: loader.item !== null
    }
    Connections {
        target: loader.item
        ignoreUnknownSignals: true
        function onAnswered(a) {
            root.answered(a);
        }
    }
}
