pragma Singleton

import Quickshell
import QtQuick

// The Passwords app's sizes: the
// float size (as music and calendar), the most of a monitor it takes, the
// smallest size, the sidebar, the list, the detail's label column, rows.
// The rest is Look's.
Singleton {
    readonly property var floatSize: ({
            w: 1760,
            h: 1040
        })
    readonly property real floatShare: 0.8
    readonly property var windowMin: ({
            w: 760,
            h: 520
        })
    readonly property int sidebar: 272
    readonly property int list: 400
    // Narrower windows hide the sidebar (the header's menu button shows it).
    readonly property int roomy: 1180
    readonly property int search: 320
    // A list row and its avatar; the detail's avatar.
    readonly property int row: 56
    readonly property int rowAvatar: 36
    readonly property int heroAvatar: 64
    // The detail's rows: height and the label column.
    readonly property int factRow: 52
    readonly property int factKey: 150
    readonly property int detailMax: 900
    // The code ring.
    readonly property int ring: 28
    readonly property int ringStroke: 3
    // The generator popover.
    readonly property int generator: 420
    // Seconds a shown password stays.
    readonly property int showFor: 20
}
