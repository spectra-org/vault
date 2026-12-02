import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// A row of a sheet's list (a passkey, a login, a save
// target): an optional radio dot, an optional glyph tile, the name and a
// quiet line, things at the end (the children: the account chip, a code).
// The selected one tinted, its radio filled.
//   name, description, icon ("" no tile), radio (show the dot), selected
//   trailing: the children (default)
//   clicked()
ListRow {
    id: root

    property string name: ""
    property string description: ""
    property string icon: ""
    property bool radio: false
    default property alias trailing: endRow.data

    height: VaultLook.row
    Accessible.name: name + (description !== "" ? ", " + description : "")

    Rectangle {
        id: dot
        visible: root.radio
        x: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        width: VaultLook.radio
        height: width
        radius: width / 2
        color: "transparent"
        border.width: root.selected ? Look.space.xs + 1 : Look.stroke.ring
        border.color: root.selected ? Theme.primary : Theme.outline
        Behavior on border.width {
            SmallAnim {}
        }
    }
    Rectangle {
        id: tile
        visible: root.icon !== ""
        anchors.left: dot.visible ? dot.right : parent.left
        anchors.leftMargin: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        width: VaultLook.rowIcon
        height: width
        radius: Look.radiusSmall - Look.space.xs / 2
        color: Theme.surfaceContainerHigh

        Icon {
            anchors.centerIn: parent
            name: root.icon
            size: Look.icon.lg - Look.space.xs / 2
            filled: true
            color: Theme.primary
        }
    }
    Column {
        anchors.left: tile.visible ? tile.right : dot.visible ? dot.right : parent.left
        anchors.leftMargin: Look.space.md
        anchors.right: endRow.left
        anchors.rightMargin: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        spacing: Look.space.xs / 2

        Label {
            width: parent.width
            role: "title"
            color: root.fg
            elide: Text.ElideRight
            text: root.name
        }
        Label {
            visible: text !== ""
            width: parent.width
            role: "bodySmall"
            color: root.selected ? root.fgVariant : Theme.outline
            elide: Text.ElideRight
            text: root.description
        }
    }
    Row {
        id: endRow
        anchors.right: parent.right
        anchors.rightMargin: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        spacing: Look.space.sm
    }
}
