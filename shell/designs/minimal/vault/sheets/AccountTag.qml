import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// An account's chip on a sheet row: its name in its colour
// (primary or tertiary) on a quiet pill.
//   name, tone ("primary" | "tertiary"), icon (a trailing glyph, "" none)
Rectangle {
    id: root

    property string name: ""
    property string tone: "primary"
    property string icon: ""

    width: row.implicitWidth + 2 * Look.space.sm
    height: Look.icon.md + Look.space.xs
    radius: height / 2
    color: tone === "tertiary" ? Theme.secondaryContainer : Theme.surfaceContainerHigh

    Row {
        id: row
        anchors.centerIn: parent
        spacing: Look.space.xs / 2

        Label {
            anchors.verticalCenter: parent.verticalCenter
            role: "caption"
            font.weight: Font.Medium
            font.variableAxes: ({
                    "wght": Font.Medium
                })
            color: root.tone === "tertiary" ? Theme.tertiary : Theme.primary
            text: root.name
        }
        Icon {
            visible: root.icon !== ""
            anchors.verticalCenter: parent.verticalCenter
            name: root.icon
            size: Look.icon.sm
            color: root.tone === "tertiary" ? Theme.tertiary : Theme.primary
        }
    }
}
