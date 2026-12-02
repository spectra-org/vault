import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// A sheet's error line: a glyph and the words in error.
//   text ("" hidden)
Row {
    id: root

    property string text: ""

    visible: text !== ""
    spacing: Look.space.sm

    Icon {
        anchors.verticalCenter: parent.verticalCenter
        name: "error"
        size: Look.icon.sm
        filled: true
        color: Theme.error
    }
    Label {
        anchors.verticalCenter: parent.verticalCenter
        width: Math.min(implicitWidth, (root.parent?.width ?? implicitWidth) - Look.icon.sm - Look.space.sm)
        role: "body"
        color: Theme.error
        wrapMode: Text.Wrap
        text: root.text
    }
}
