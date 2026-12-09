import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// The note on VK1 while no key is held for a finger (FV2): the master
// password (or PIN) is needed once, then the finger unlocks.
//   parts: [bold, rest] (sheets.js fingerNeeds), null hides it
Rectangle {
    id: root

    property var parts: null

    visible: parts !== null
    implicitHeight: col.height + 2 * Look.space.md
    radius: Look.radiusNormal
    color: Theme.surfaceContainerHigh

    Icon {
        id: glyph
        x: Look.space.md
        y: Look.space.md
        name: "restart_alt"
        size: Look.icon.md
        color: Theme.yellow
    }
    Column {
        id: col
        anchors.left: glyph.right
        anchors.leftMargin: Look.space.sm
        anchors.right: parent.right
        anchors.rightMargin: Look.space.md
        y: Look.space.md
        spacing: Look.space.xs / 2

        Label {
            width: parent.width
            role: "bodyStrong"
            wrapMode: Text.Wrap
            text: root.parts?.[0] ?? ""
        }
        Label {
            width: parent.width
            role: "bodySmall"
            color: Theme.onSurfaceVariant
            wrapMode: Text.Wrap
            text: root.parts?.[1] ?? ""
        }
    }
}
