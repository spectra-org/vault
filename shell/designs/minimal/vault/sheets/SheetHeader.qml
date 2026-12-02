import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// A sheet's question beside its glyph tile (PK1, PN1, WL1,
// SS1): the question (headline, wraps), an optional quiet line under it,
// things at the end (the children: SS1's countdown).
//   icon, title, subtitle; trailing (default)
Item {
    id: root

    property string icon: ""
    property string title: ""
    property string subtitle: ""
    default property alias trailing: endRow.data

    width: parent?.width ?? 0
    height: Math.max(VaultLook.tile, words.height)

    SheetTile {
        id: tile
        anchors.verticalCenter: parent.verticalCenter
        icon: root.icon
    }
    Column {
        id: words
        anchors.left: tile.right
        anchors.leftMargin: Look.space.lg
        anchors.right: endRow.left
        anchors.rightMargin: endRow.width > 0 ? Look.space.md : 0
        anchors.verticalCenter: parent.verticalCenter
        spacing: Look.space.xs / 2

        Label {
            width: parent.width
            role: "headline"
            wrapMode: Text.Wrap
            maximumLineCount: 3
            elide: Text.ElideRight
            text: root.title
        }
        Label {
            visible: text !== ""
            width: parent.width
            role: "bodySmall"
            color: Theme.outline
            elide: Text.ElideRight
            text: root.subtitle
        }
    }
    Row {
        id: endRow
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
    }
}
