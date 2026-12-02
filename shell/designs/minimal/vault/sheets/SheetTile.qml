import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// The glyph tile beside a sheet's question (passkey, key_off,
// password, terminal): a rounded square in secondaryContainer, the glyph in
// primary (green on a success).
//   icon, good (the success colours), size (the side; a smaller tile has a
//   smaller glyph)
Rectangle {
    id: root

    property string icon: ""
    property bool good: false
    property int size: VaultLook.tile

    width: size
    height: width
    radius: Look.radiusNormal - Look.space.xs / 2
    color: good ? Qt.alpha(Theme.green, 0.16) : Theme.secondaryContainer

    Icon {
        anchors.centerIn: parent
        name: root.icon
        size: root.size >= VaultLook.tile ? Look.icon.xl - Look.space.xs : Look.icon.lg
        filled: true
        color: root.good ? Theme.green : Theme.primary
    }
}
