import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// A sheet's list: its rows in a column, scrolling past
// VaultLook.maxRows; keeps the selected row in view.
//   rows: the content's height drives it; content: the rows (default)
//   reveal(y, h): scroll so that band shows
StyledFlickable {
    id: root

    default property alias content: col.data
    property real maxHeight: VaultLook.maxRows * (VaultLook.row + Look.space.xs)

    height: Math.min(col.height, maxHeight)
    contentHeight: col.height
    clip: true
    interactive: col.height > height

    function reveal(y: real, h: real): void {
        if (y < contentY)
            contentY = y;
        else if (y + h > contentY + height)
            contentY = y + h - height;
    }

    Column {
        id: col
        width: root.width
        spacing: Look.space.xs
    }
}
