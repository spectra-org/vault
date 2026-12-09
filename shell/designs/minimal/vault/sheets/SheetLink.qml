import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// A link on a sheet: words in primary that do one thing ("Use PIN").
//   text; clicked()
Item {
    id: root

    property string text: ""

    signal clicked

    implicitWidth: label.implicitWidth
    implicitHeight: label.implicitHeight

    Label {
        id: label
        role: "bodyStrong"
        color: Theme.primary
        text: root.text
    }
    MouseArea {
        anchors.fill: parent
        cursorShape: Qt.PointingHandCursor
        onClicked: root.clicked()
    }
}
