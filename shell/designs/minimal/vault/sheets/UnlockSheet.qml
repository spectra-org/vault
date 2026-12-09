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
// With the finger (FV2, decision 171): while the service's reader listens
// the sheet opens on the print ("Touch the reader…"), "Use PIN" and "Use
// master password" as links; a digit (or any key without a PIN) switches
// to typing and goes in. The service opens the account on a match; the
// sheet only shows it. No key held: a note says the master password or PIN
// is needed once; the reader out: one line says why.
//   sheet:  {id, kind: "unlock", account, email, server, pin, reason, error,
//            finger?: {state, tries_left, hint, why, max_age_h}}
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
    // Typing chosen over the finger (a link, a key).
    property bool typing: false
    readonly property string account: sheet?.account ?? ""
    readonly property string error: sheet?.error ?? ""
    readonly property var finger: sheet?.finger ?? null
    readonly property bool fingerFirst: S.fingerLive(finger) && (!typing || finger.state === "matched")

    signal answered(var a)

    width: card.width
    height: card.height

    function unlock(): void {
        if (busy || fingerFirst)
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
        typing = true;
        (usePin ? pinBoxes.input : field.input).text = s;
    }
    function switchMethod(): void {
        if (fingerFirst) {
            type(usePin);
            return;
        }
        if (sheet?.pin !== true)
            return;
        usePin = !usePin;
        focusInput();
    }
    // From the finger to typing: the PIN (`pin`) or the master password.
    function type(pin: bool): void {
        usePin = pin && sheet?.pin === true;
        typing = true;
        focusInput();
    }
    function focusInput(): void {
        if (fingerFirst)
            root.forceActiveFocus();
        else if (usePin)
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
        } else if (root.fingerFirst && event.text !== "" && event.text.trim() !== "") {
            // The key that switched goes in.
            root.type(sheet?.pin === true && /^[0-9]$/.test(event.text));
            (root.usePin ? pinBoxes.input : field.input).text += event.text;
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

        // The finger first (FV2).
        FingerDisc {
            visible: root.fingerFirst
            anchors.horizontalCenter: parent.horizontalCenter
            mode: root.finger?.state ?? "waiting"
        }
        Column {
            visible: root.fingerFirst
            width: parent.width
            spacing: Look.space.xs / 2

            Label {
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                role: "headline"
                wrapMode: Text.Wrap
                color: root.finger?.state === "no_match" ? Theme.error : root.finger?.state === "matched" ? Theme.green : Theme.onSurface
                text: S.fingerTitle(root.finger, "unlock " + root.account)
            }
            Label {
                visible: text !== ""
                width: parent.width
                horizontalAlignment: Text.AlignHCenter
                role: "bodySmall"
                color: Theme.onSurfaceVariant
                text: S.fingerTries(root.finger)
            }
        }
        Row {
            visible: root.fingerFirst && root.finger?.state !== "matched"
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: Look.space.lg

            SheetLink {
                visible: root.sheet?.pin === true
                text: "Use PIN"
                onClicked: root.type(true)
            }
            SheetLink {
                text: "Use master password"
                onClicked: root.type(false)
            }
        }

        // Typing.
        FingerNote {
            width: parent.width
            parts: root.fingerFirst ? null : S.fingerNeeds(root.finger, root.account, root.sheet?.pin === true)
        }
        SheetInfo {
            width: parent.width
            text: root.fingerFirst ? "" : S.fingerLine(root.finger, root.usePin)
        }
        PinBoxes {
            id: pinBoxes
            visible: !root.fingerFirst && root.usePin
            anchors.horizontalCenter: parent.horizontalCenter
            error: root.error !== ""
            onAccepted: root.unlock()
        }
        SecretField {
            id: field
            visible: !root.fingerFirst && !root.usePin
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
        Row {
            visible: !root.fingerFirst && (root.sheet?.pin === true || S.fingerLive(root.finger))
            anchors.horizontalCenter: parent.horizontalCenter
            spacing: Look.space.lg

            SheetLink {
                visible: root.sheet?.pin === true
                text: root.usePin ? "Use master password" : "Use PIN"
                onClicked: root.switchMethod()
            }
            SheetLink {
                visible: S.fingerLive(root.finger)
                text: "Use fingerprint"
                onClicked: {
                    root.typing = false;
                    root.focusInput();
                }
            }
        }
        SheetButton {
            visible: root.fingerFirst
            width: parent.width
            text: "Cancel"
            onClicked: root.cancel()
        }
        Row {
            visible: !root.fingerFirst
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
