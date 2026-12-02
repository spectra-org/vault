import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// An account's avatar on a sheet (VK1, VA1): a circle in the
// account's colour with its initial, a lock badge in the corner while
// locked.
//   name:  the account
//   tone:  "primary" | "tertiary" (sheets.js tone)
//   size:  the circle's diameter
//   badge: the badge's glyph ("" none)
Item {
    id: root

    property string name: ""
    property string tone: "primary"
    property int size: VaultLook.avatar
    property string badge: ""

    readonly property color fill: tone === "tertiary" ? Theme.tertiary : Theme.primary
    readonly property color ink: tone === "tertiary" ? Theme.onTertiary : Theme.onPrimary

    width: size
    height: size

    Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: root.fill

        Label {
            anchors.centerIn: parent
            role: root.size >= VaultLook.avatar ? "headlineLarge" : "title"
            color: root.ink
            text: (root.name.trim()[0] ?? "?").toUpperCase()
        }
    }
    Rectangle {
        visible: root.badge !== ""
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.margins: -Look.stroke.ring
        width: VaultLook.avatarBadge
        height: width
        radius: width / 2
        color: Look.surfaceColor("normal")

        Icon {
            anchors.centerIn: parent
            name: root.badge
            size: Look.icon.sm
            filled: true
            color: Theme.onSurface
        }
    }
}
