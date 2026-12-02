import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// A sheet's button: Button K1's pill (ButtonBase) with an
// optional key hint at the end and a quiet danger kind (SS1's Deny).
//   text, icon, keys (the hint, "" none)
//   kind: "filled" (the default action) | "tonal" | "danger"
//   clicked()
ButtonBase {
    id: root

    property string text: ""
    property string icon: ""
    property string keys: ""
    property string kind: "tonal"

    fill: kind === "filled" ? Theme.primary : kind === "danger" ? Qt.alpha(Theme.error, 0.14) : Theme.surfaceContainerHigh
    contentColor: kind === "filled" ? Theme.onPrimary : kind === "danger" ? Theme.error : Theme.onSurface

    implicitWidth: row.implicitWidth + 2 * Look.space.lg
    implicitHeight: Look.control.md
    Accessible.name: text

    Row {
        id: row
        anchors.centerIn: parent
        spacing: Look.space.sm

        Icon {
            visible: root.icon !== ""
            anchors.verticalCenter: parent.verticalCenter
            name: root.icon
            size: Look.icon.md
            color: root.contentColor
        }
        Label {
            anchors.verticalCenter: parent.verticalCenter
            role: "bodyStrong"
            color: root.contentColor
            text: root.text
        }
        Kbd {
            visible: root.keys !== ""
            anchors.verticalCenter: parent.verticalCenter
            opacity: 0.75
            ink: root.contentColor
            text: root.keys
        }
    }
}
