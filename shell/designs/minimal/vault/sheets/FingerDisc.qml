import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// FV2's print: a disc in primaryContainer with the fingerprint glyph; a
// ring that breathes while a finger is on the reader, the error colours on
// a no-match, green with a check on a match.
//   mode:  the finger's state ("waiting", "reading", "retry", "no_match",
//          "matched")
//   size:  the disc's diameter (VaultLook.fingerDisc or fingerDiscSmall)
Item {
    id: root

    property string mode: "waiting"
    property int size: VaultLook.fingerDisc
    readonly property bool bad: mode === "no_match"
    readonly property bool good: mode === "matched"

    width: size
    height: size

    Rectangle {
        id: ring
        visible: root.mode === "reading"
        anchors.centerIn: parent
        width: root.size + 2 * VaultLook.ringStroke
        height: width
        radius: width / 2
        color: Qt.alpha(Theme.primary, 0.4)

        SequentialAnimation on opacity {
            running: ring.visible
            loops: Animation.Infinite
            NumberAnimation {
                from: 1
                to: 0.4
                duration: 600
                easing.type: Easing.InOutQuad
            }
            NumberAnimation {
                from: 0.4
                to: 1
                duration: 600
                easing.type: Easing.InOutQuad
            }
        }
    }
    Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: root.bad ? Theme.errorContainer : root.good ? Qt.alpha(Theme.green, 0.2) : Theme.primaryContainer

        Icon {
            anchors.centerIn: parent
            name: root.good ? "check" : "fingerprint"
            size: root.size >= VaultLook.fingerDisc ? Look.icon.xl + Look.space.xl : Look.icon.xl + Look.space.xs
            color: root.bad ? Theme.error : root.good ? Theme.green : Theme.primary
        }
    }
}
