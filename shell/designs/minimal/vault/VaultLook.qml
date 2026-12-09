pragma Singleton

import QtQuick
import Quickshell
import ".."

// The vault's own sizes, on Look's scale
// where it has one: the sheets (VK1, PK1, PN1, WL1, SS1) and the accounts
// window (VA1).
Singleton {
    // A sheet's width; WL1's wider one (the action buttons in one row).
    readonly property int sheetWidth: 440
    readonly property int sheetWide: 520
    // The gap between a sheet's parts (the mockup's 14, one scale step).
    readonly property int sheetGap: Look.space.md
    // VK1's avatar (the account's colour, its initial) and its lock badge.
    readonly property int avatar: Look.control.lg + Look.space.lg
    readonly property int avatarBadge: Look.icon.lg - Look.space.xs / 2
    // The square glyph tile beside a sheet's question.
    readonly property int tile: Look.control.lg
    // PIN boxes (VK1): the field is `pinBoxes` wide; a longer PIN scrolls.
    readonly property var pinBox: ({
            w: Look.control.md + Look.space.xs,
            h: Look.control.lg + Look.space.xs
        })
    readonly property int pinBoxes: 6
    // A list row (passkeys, logins, save targets) and its glyph tile.
    readonly property int row: Look.control.lg + Look.space.sm
    readonly property int rowIcon: Look.control.md - Look.space.xs
    // A radio dot.
    readonly property int radio: Look.icon.sm + Look.space.xs / 2
    // At most this many rows show before the list scrolls.
    readonly property int maxRows: 5
    // SS1's countdown ring and its stroke; the facts' key column.
    readonly property int ring: Look.control.md
    readonly property int ringStroke: Look.space.xs
    // FV2: the print on the unlock sheet, and beside PK1's passkeys.
    readonly property int fingerDisc: 2 * Look.control.lg
    readonly property int fingerDiscSmall: Look.control.lg + Look.space.lg
    readonly property int factsKey: 110
    // The scrim over the focused monitor (the mockup's 55 %).
    readonly property real scrim: 0.55
    // A key hint's corners (the mockup's 6).
    readonly property int kbdRadius: Look.space.xs + Look.space.xs / 2
    // VA1: the accounts window, its list column, when it turns into steps.
    readonly property size accountsWindow: Qt.size(984, 680)
    readonly property size accountsMin: Qt.size(420, 440)
    readonly property int accountList: 240
    readonly property int accountsNarrow: 640
    readonly property int accountKey: 128
    // AF1, the autofill bubble: its width, the notch's half
    // size and gap to the field, the code ring.
    readonly property int bubbleWidth: 340
    readonly property int notch: Look.space.sm - 1
    readonly property int bubbleRing: Look.control.sm
    // SV1, the save offer (115): its width, its glyph tile, and how far
    // below the browser window's top it sits (past a tab strip and toolbar).
    readonly property int saveWidth: 360
    readonly property int saveTile: Look.control.md
    readonly property int browserBar: 88
}
