import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."

// A short note from the vault (the fill key's "No login field here"): a
// floating pill, no keyboard, gone by itself.
//   text
Surface {
    id: root

    property string text: ""

    width: row.width + 2 * Look.space.xl
    height: Look.control.lg
    level: "normal"
    radius: Look.radiusFull
    floating: true

    Row {
        id: row
        anchors.centerIn: parent
        spacing: Look.space.sm

        Icon {
            anchors.verticalCenter: parent.verticalCenter
            name: "password"
            size: Look.icon.sm
            color: Theme.onSurfaceVariant
        }
        Label {
            anchors.verticalCenter: parent.verticalCenter
            role: "body"
            color: Theme.onSurface
            text: root.text
        }
    }
}
