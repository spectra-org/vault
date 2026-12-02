import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// Who asks (VK1's reason line): a quiet pill with a glyph,
// the asker in medium weight and the rest.
//   parts: [glyph, the asker, the rest] (sheets.js reason), null: hidden
Rectangle {
    id: root

    property var parts: null
    // The most it may take (the sheet's column).
    property real maxWidth: 400

    readonly property real _textRoom: maxWidth - 2 * Look.space.md - Look.icon.sm - Look.space.sm

    visible: parts !== null
    width: row.width + 2 * Look.space.md
    height: Look.control.sm
    radius: height / 2
    color: Theme.surface

    Row {
        id: row
        anchors.centerIn: parent
        spacing: Look.space.sm

        Icon {
            anchors.verticalCenter: parent.verticalCenter
            name: root.parts?.[0] ?? ""
            size: Look.icon.sm
            filled: true
            color: Theme.primary
        }
        Row {
            anchors.verticalCenter: parent.verticalCenter

            Label {
                id: who
                width: Math.min(implicitWidth, root._textRoom)
                role: "label"
                elide: Text.ElideRight
                text: root.parts?.[1] ?? ""
            }
            Label {
                width: Math.min(implicitWidth, Math.max(0, root._textRoom - who.width))
                role: "bodySmall"
                color: Theme.onSurfaceVariant
                elide: Text.ElideRight
                text: root.parts?.[2] ?? ""
            }
        }
    }
}
