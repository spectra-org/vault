import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../../../modules/vault/sheets.js" as S

// The autofill bubble's inline unlock: the account's PIN (or the master
// password) and "Use master password". With the finger (FV2, decision
// 171): while the service's reader listens it is the small print ("Touch
// the reader to fill", "Use PIN" to type); a typed key switches too. No
// key held: one line says an unlock comes first.
//   sheet: the bubble's sheet (`locked` set); accepted(): Enter in a field
Column {
    id: root

    property var sheet: null
    // The master password instead of the PIN.
    property bool password: false
    // Typing chosen over the finger.
    property bool typing: false
    readonly property var finger: sheet?.finger ?? null
    readonly property bool fingerFirst: S.fingerLive(finger) && (!typing || finger.state === "matched")
    readonly property bool hasPin: sheet?.pin ?? false

    signal accepted

    spacing: Look.space.sm

    // What was typed ({secret, method}), the fields cleared.
    function take(): var {
        return {
            secret: password ? secretField.take() : pins.take(),
            method: password ? "password" : "pin"
        };
    }
    // What shows as typed (the gallery; a real bubble is typed into).
    function fill(s: string): void {
        (password ? secretField.input : pins.input).text = s;
    }
    // From the finger to typing: the PIN (`pin`) or the master password.
    function typeInstead(pin: bool): void {
        password = !(pin && hasPin);
        typing = true;
        (password ? secretField : pins).forceActiveFocus();
    }
    // A key while the finger is first: typing, the key goes in.
    function typeKey(text: string): bool {
        if (!fingerFirst || text === "" || text.trim() === "")
            return false;
        typeInstead(hasPin && /^[0-9]$/.test(text));
        (password ? secretField.input : pins.input).text += text;
        return true;
    }
    onVisibleChanged: typing = false

    FingerCheck {
        visible: root.fingerFirst
        x: Look.space.sm
        width: root.width - 2 * Look.space.sm
        finger: root.finger
        verb: "fill"
        link: root.hasPin ? "Use PIN" : "Use master password"
        onTypeChosen: root.typeInstead(true)
    }
    Label {
        visible: !root.fingerFirst
        x: Look.space.sm
        role: "bodySmall"
        color: Theme.onSurfaceVariant
        text: root.password || !root.hasPin ? "Enter the master password to fill" : "Enter your PIN to fill"
    }
    PinBoxes {
        id: pins
        visible: !root.fingerFirst && !root.password && root.hasPin
        x: Look.space.sm
        focus: visible && root.visible
        error: (root.sheet?.error ?? "") !== ""
        onAccepted: root.accepted()
    }
    SecretField {
        id: secretField
        visible: !root.fingerFirst && (root.password || !root.hasPin)
        width: root.width
        placeholder: "Master password"
        focus: visible && root.visible
        error: (root.sheet?.error ?? "") !== ""
        onAccepted: root.accepted()
    }
    Label {
        visible: (root.sheet?.error ?? "") !== ""
        x: Look.space.sm
        width: root.width - 2 * Look.space.sm
        role: "bodySmall"
        color: Theme.error
        wrapMode: Text.Wrap
        text: root.sheet?.error ?? ""
    }
    Label {
        visible: text !== ""
        x: Look.space.sm
        width: root.width - 2 * Look.space.sm
        role: "bodySmall"
        color: Theme.onSurfaceVariant
        wrapMode: Text.Wrap
        text: root.fingerFirst ? "" : S.fingerShort(root.finger, !root.password && root.hasPin)
    }
    ListRow {
        visible: !root.fingerFirst && root.hasPin
        width: root.width
        implicitHeight: Look.control.md
        radius: Look.radiusSmall
        Accessible.name: root.password ? "Use the PIN" : "Use master password"
        onClicked: root.password = !root.password

        Label {
            x: Look.space.md
            anchors.verticalCenter: parent.verticalCenter
            role: "bodyStrong"
            color: Theme.primary
            text: root.password ? "Use the PIN" : "Use master password"
        }
    }
}
