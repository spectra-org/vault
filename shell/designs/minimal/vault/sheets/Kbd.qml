import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// A key hint (WL1): the key's name in a hairline box.
//   text, color (the text and the line; default quiet)
Rectangle {
    id: root

    property string text: ""
    property color ink: Theme.onSurfaceVariant

    width: label.implicitWidth + 2 * Look.space.sm - Look.space.xs / 2
    height: label.implicitHeight + Look.space.xs
    radius: VaultLook.kbdRadius
    color: "transparent"
    border.width: Look.stroke.hairline
    border.color: Qt.alpha(root.ink, 0.45)

    Label {
        id: label
        anchors.centerIn: parent
        role: "caption"
        font.weight: Font.Medium
        font.variableAxes: ({
                "wght": Font.Medium
            })
        color: root.ink
        text: root.text
    }
}
