import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../../../modules/vault/sheets.js" as S

// VK1, unlock one account: the account's
// avatar, its name and server, who asks, then the PIN (six boxes, when one
// is set) or the master password, the error of the last try, Cancel and
// Unlock. "Use master password" (or Tab) switches. Enter unlocks, Esc
// cancels. What is typed goes to the service once and is cleared.
//   sheet:  {id, kind: "unlock", account, email, server, pin, reason, error}
//   vault:  the service's state (the account's colour)
//   busy:   an answer is on its way (the service unlocks)
//   answered(a): {ok, secret, method} or {ok: false}
FocusScope {
    id: root

    property var sheet: null
    property var vault: null
    property bool busy: false
    // The PIN boxes show (the sheet opens on them when a PIN is set).
    property bool usePin: sheet?.pin === true
    readonly property string account: sheet?.account ?? ""
    readonly property string error: sheet?.error ?? ""

    signal answered(var a)

    width: card.width
    height: card.height

    function unlock(): void {
        if (busy)
            return;
        const s = usePin ? pinBoxes.take() : field.take();
        if (s === "")
            return;
        root.answered({
            ok: true,
            secret: s,
            method: usePin ? "pin" : "password"
        });
    }
    function cancel(): void {
        pinBoxes.take();
        field.take();
        root.answered({
            ok: false
        });
    }
    // What shows as typed (the gallery; a real sheet is typed into).
    function fill(s: string): void {
        (usePin ? pinBoxes.input : field.input).text = s;
    }
    function switchMethod(): void {
        if (sheet?.pin !== true)
            return;
        usePin = !usePin;
        focusInput();
    }
    function focusInput(): void {
        if (usePin)
            pinBoxes.forceActiveFocus();
        else
            field.forceActiveFocus();
    }
    Component.onCompleted: focusInput()
    onSheetChanged: {
        if (error !== "")
            card.shake();
        focusInput();
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape) {
            root.cancel();
            event.accepted = true;
        } else if (event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab) {
            root.switchMethod();
            event.accepted = true;
        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            root.unlock();
            event.accepted = true;
        }
    }

    SheetCard {
        id: card

        SheetAvatar {
            anchors.horizontalCenter: parent.horizontalCenter
            name: root.account
            tone: S.tone(root.vault, root.account)
            badge: "lock"
        }
        Column {
            width: parent.width
            spacing: Look.space.xs / 2

            Label {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                role: "title"
                elide: Text.ElideRight
                text: "Unlock " + root.account
            }
            Label {
                visible: text !== ""
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                role: "bodySmall"
                color: Theme.outline
                elide: Text.ElideMiddle
                text: [root.sheet?.email, root.sheet?.server].filter(s => s).join(" · ")
            }
        }
        SheetReason {
            anchors.horizontalCenter: parent.horizontalCenter
            maxWidth: parent.width
            parts: S.reason(root.sheet?.reason, root.account)
        }
        PinBoxes {
            id: pinBoxes
            visible: root.usePin
            anchors.horizontalCenter: parent.horizontalCenter
            error: root.error !== ""
            onAccepted: root.unlock()
        }
        SecretField {
            id: field
            visible: !root.usePin
            width: parent.width
            icon: "password"
            placeholder: "Master password for " + root.account
            error: root.error !== ""
            onAccepted: root.unlock()
        }
        SheetError {
            width: parent.width
            text: root.error
        }
        Item {
            visible: root.sheet?.pin === true
            anchors.horizontalCenter: parent.horizontalCenter
            width: switchLabel.implicitWidth
            height: switchLabel.implicitHeight

            Label {
                id: switchLabel
                role: "bodyStrong"
                color: Theme.primary
                text: root.usePin ? "Use master password" : "Use PIN"
            }
            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: root.switchMethod()
            }
        }
        Row {
            width: parent.width
            spacing: Look.space.sm

            SheetButton {
                width: (parent.width - Look.space.sm) / 2
                text: "Cancel"
                onClicked: root.cancel()
            }
            SheetButton {
                width: (parent.width - Look.space.sm) / 2
                kind: "filled"
                enabled: !root.busy
                text: root.busy ? "Unlocking…" : "Unlock"
                onClicked: root.unlock()
            }
        }
    }
}
