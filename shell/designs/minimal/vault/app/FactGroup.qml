import QtQuick
import "../../../../core"
import "../.."
import "../../blocks"

// A group of detail rows (PD1): an optional title above
// (SB1's small capitals), the rows on an inset card with a hairline
// between them. Rows are the children (FactRow or any item); invisible
// ones take no room.
//   title
Column {
    id: root

    property string title: ""
    default property alias rows: rowsColumn.data

    spacing: Look.space.xs

    Label {
        visible: root.title !== ""
        x: Look.space.xs
        role: "label"
        color: Theme.onSurfaceVariant
        font.capitalization: Font.AllUppercase
        font.letterSpacing: 0.5
        text: root.title
    }
    Rectangle {
        width: root.width
        height: rowsColumn.implicitHeight
        radius: Look.radiusNormal
        color: Look.surfaceColor("normal")
        clip: true

        Column {
            id: rowsColumn
            width: parent.width
        }
        // The hairlines between visible rows.
        Repeater {
            model: rowsColumn.children.length

            Rectangle {
                required property int index
                readonly property Item row: rowsColumn.children[index] ?? null
                visible: row !== null && row.visible && row.y > 0
                y: row?.y ?? 0
                width: parent.width
                height: Look.stroke.hairline
                color: Look.surfaceColor("high")
            }
        }
    }
}
