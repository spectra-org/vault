import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// A vault sheet's card: a floating
// surface with the large corners, the parts in one column (padding xl,
// VaultLook.sheetGap apart; a centred part anchors itself).
//   wide:    WL1's width
//   shake(): a short sideways shake (a wrong password)
//   content: the parts (default)
Surface {
    id: root

    property bool wide: false
    default property alias content: col.data
    readonly property alias column: col

    width: wide ? VaultLook.sheetWide : VaultLook.sheetWidth
    height: col.height + 2 * Look.space.xl
    level: "normal"
    radius: Look.radiusLarge
    floating: true

    function shake(): void {
        shaker.restart();
    }

    transform: Translate {
        id: offset
    }
    SequentialAnimation {
        id: shaker
        NumberAnimation {
            target: offset
            property: "x"
            to: -Look.space.sm
            duration: 50
        }
        NumberAnimation {
            target: offset
            property: "x"
            to: Look.space.sm
            duration: 80
        }
        NumberAnimation {
            target: offset
            property: "x"
            to: -Look.space.xs
            duration: 70
        }
        NumberAnimation {
            target: offset
            property: "x"
            to: 0
            duration: 60
        }
    }

    Column {
        id: col
        x: Look.space.xl
        y: Look.space.xl
        width: root.width - 2 * Look.space.xl
        spacing: VaultLook.sheetGap
    }
}
