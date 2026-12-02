import Quickshell
import Quickshell.Wayland
import QtQuick
import "../../../../core"
import "../.."
import ".."

// SV1's surface (115): the save offer at the browser window's top right,
// inside it, below its toolbar (VaultLook.browserBar); the window unknown
// (w 0): the focused monitor's top right. Kept on the screen the window is
// on, clamped to it. An overlay layer without the keyboard: clicks only,
// typing stays in the browser; only the card takes input (the shadow's room
// around it does not).
//   sheet: the service's `save_login` sheet
//   answered(a): as SaveLoginCard
PanelWindow {
    id: root

    property var sheet: null
    // The focused monitor's screen (where it goes when the window is unknown).
    property var focusedScreen: null

    signal answered(var a)

    readonly property bool known: (sheet?.w ?? 0) > 0
    readonly property int cx: known ? sheet.x + sheet.w / 2 : 0
    readonly property int cy: known ? sheet.y + Math.max(1, sheet.h ?? 0) / 2 : 0
    readonly property var scr: (known ? Quickshell.screens.find(s => cx >= s.x && cx < s.x + s.width && cy >= s.y && cy < s.y + s.height) : null) ?? focusedScreen ?? Quickshell.screens[0] ?? null
    readonly property int room: Look.shadowRoom
    // The card's top right in the screen's coordinates.
    readonly property int right: known ? sheet.x + sheet.w - (scr?.x ?? 0) - Look.space.md : (scr?.width ?? 0) - Look.space.lg
    readonly property int top: known ? sheet.y - (scr?.y ?? 0) + VaultLook.browserBar : Look.space.lg

    screen: scr
    anchors.top: true
    anchors.left: true
    margins.left: Math.max(0, Math.min(right - card.width, (scr?.width ?? 0) - card.width) - room)
    margins.top: Math.max(0, Math.min(top, (scr?.height ?? 0) - card.height) - room)
    implicitWidth: card.width + 2 * room
    implicitHeight: card.height + 2 * room
    exclusionMode: ExclusionMode.Ignore
    WlrLayershell.layer: WlrLayer.Overlay
    WlrLayershell.namespace: "spectra-vault-save"
    WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
    color: "transparent"
    mask: Region {
        item: card
    }

    SaveLoginCard {
        id: card
        x: root.room
        y: root.room
        width: implicitWidth
        height: implicitHeight
        sheet: root.sheet
        onAnswered: a => root.answered(a)
    }
}
