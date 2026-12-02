import QtQuick
import "../../../../core"
import "../.."
import "../../blocks"
import "."

// One row of the detail (PD1): the label in its column, the
// value, then its own pieces (a tag, the code ring) and the actions,
// which show on hover (always when `pinned`).
//   key, value, role (the value's type role), mono (a shown secret), wrap,
//   tone: "" | "code" | "quiet"
//   actions: [{icon, name, act}] → acted(act)
//   extra: items before the actions (default property)
Item {
    id: root

    property string key: ""
    property string value: ""
    property string role: "body"
    property bool mono: false
    property bool wrap: false
    property string tone: ""
    property var actions: []
    property bool pinned: false
    default property alias extra: extras.data

    signal acted(string act)

    readonly property bool hovered: hover.hovered
    implicitHeight: Math.max(PasswordsLook.factRow, valueLabel.implicitHeight + 2 * Look.space.md)

    HoverHandler {
        id: hover
    }
    Rectangle {
        anchors.fill: parent
        color: Theme.onSurface
        opacity: root.hovered && root.actions.length > 0 ? Look.stateLayer.hover : 0
        Behavior on opacity {
            SmallAnim {}
        }
    }
    Label {
        id: keyLabel
        x: Look.space.lg
        width: PasswordsLook.factKey
        anchors.verticalCenter: parent.verticalCenter
        role: "body"
        color: Theme.onSurfaceVariant
        elide: Text.ElideRight
        text: root.key
    }
    Label {
        id: valueLabel
        anchors.left: keyLabel.right
        anchors.leftMargin: Look.space.md
        anchors.right: tail.left
        anchors.rightMargin: Look.space.sm
        anchors.verticalCenter: parent.verticalCenter
        role: root.tone === "code" ? "headlineLarge" : root.role
        tabular: root.tone === "code"
        color: root.tone === "code" ? Theme.primary : root.tone === "quiet" ? Theme.onSurfaceVariant : Theme.onSurface
        font.family: root.mono ? "monospace" : Look.fontFamily
        font.letterSpacing: root.tone === "code" ? 1 : 0
        elide: Text.ElideRight
        wrapMode: root.wrap ? Text.Wrap : Text.NoWrap
        text: root.value
    }
    Row {
        id: tail
        anchors.right: parent.right
        anchors.rightMargin: Look.space.sm
        anchors.verticalCenter: parent.verticalCenter
        spacing: Look.space.xs

        Row {
            id: extras
            anchors.verticalCenter: parent.verticalCenter
            spacing: Look.space.sm
        }
        Repeater {
            model: root.actions

            IconButton {
                required property var modelData
                anchors.verticalCenter: parent.verticalCenter
                opacity: root.hovered || root.pinned ? 1 : 0
                size: "sm"
                kind: "plain"
                icon: modelData.icon
                accessibleName: modelData.name
                onClicked: root.acted(modelData.act)
            }
        }
    }
}
