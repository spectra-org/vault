import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// A quiet line on a sheet: an info glyph and the words, centred
// ("Fingerprint off after 3 tries. Type your PIN.").
//   text ("" hidden)
Item {
    id: root

    property string text: ""

    visible: text !== ""
    implicitHeight: Math.max(Look.icon.sm, label.height)

    Row {
        anchors.horizontalCenter: parent.horizontalCenter
        spacing: Look.space.sm

        Icon {
            anchors.verticalCenter: parent.verticalCenter
            name: "info"
            size: Look.icon.sm
            color: Theme.onSurfaceVariant
        }
        Label {
            id: label
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(implicitWidth, root.width - Look.icon.sm - Look.space.sm)
            role: "body"
            color: Theme.onSurfaceVariant
            wrapMode: Text.Wrap
            text: root.text
        }
    }
}
