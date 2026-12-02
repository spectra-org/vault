pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../../../modules/vault/sheets.js" as S

// SV1, the save offer (115, mockup SaveLogin): after a sign-in the browser
// extension caught, "Save login for <host>?" (into the picked account; the
// switch only with more than one, a locked one with a lock glyph) or
// "Update password for <item>?". Not now, Save / Update, and a quiet
// "Never for this site". No keyboard: clicks only. It answers Not now by
// itself after `timeout_s` (the count pauses while the pointer is on it).
//   sheet: {id, kind: "save_login", host, username, update, item, accounts,
//          locked, timeout_s, error}
//   counting: the timeout runs (off in the gallery)
//   answered(a): {ok, choice: "save:<account>" | "update" | "never"}
Item {
    id: root

    property var sheet: null
    property bool counting: true
    property int picked: 0
    property int secondsLeft: sheet?.timeout_s ?? 0

    signal answered(var a)

    readonly property bool updating: (sheet?.update ?? "") !== ""
    readonly property var accounts: sheet?.accounts ?? []
    readonly property string account: accounts[Math.max(0, Math.min(picked, accounts.length - 1))] ?? ""
    readonly property bool accountLocked: (sheet?.locked ?? []).includes(account)

    function choose(choice: string): void {
        root.answered(choice === "" ? {
            ok: false
        } : {
            ok: true,
            choice: choice
        });
    }

    implicitWidth: VaultLook.saveWidth
    implicitHeight: card.height

    onSheetChanged: {
        picked = 0;
        secondsLeft = sheet?.timeout_s ?? 0;
    }

    HoverHandler {
        id: hover
    }
    Timer {
        interval: 1000
        repeat: true
        running: root.counting && root.secondsLeft > 0 && !hover.hovered
        onTriggered: {
            root.secondsLeft--;
            if (root.secondsLeft <= 0)
                root.choose("");
        }
    }

    Surface {
        id: card
        width: root.width
        height: col.implicitHeight + 2 * Look.space.lg
        radius: Look.radiusNormal
        level: "normal"
        floating: true

        Column {
            id: col
            x: Look.space.lg
            y: Look.space.lg
            width: parent.width - 2 * Look.space.lg
            spacing: Look.space.md

            // The question beside its glyph.
            Row {
                width: col.width
                spacing: Look.space.md

                SheetTile {
                    anchors.verticalCenter: parent.verticalCenter
                    size: VaultLook.saveTile
                    icon: root.updating ? "password" : "key"
                }
                Column {
                    anchors.verticalCenter: parent.verticalCenter
                    width: col.width - VaultLook.saveTile - Look.space.md
                    spacing: Look.space.xs / 2

                    Label {
                        width: parent.width
                        role: "title"
                        wrapMode: Text.Wrap
                        maximumLineCount: 2
                        elide: Text.ElideRight
                        text: root.updating ? "Update password for " + (root.sheet?.item || root.sheet?.host || "this login") + "?" : "Save login for " + (root.sheet?.host ?? "") + "?"
                    }
                    Label {
                        visible: text !== ""
                        width: parent.width
                        role: "bodySmall"
                        color: Theme.onSurfaceVariant
                        elide: Text.ElideRight
                        text: [root.sheet?.username ?? "", root.updating ? S.choiceAccount(root.sheet?.update) : ""].filter(s => s !== "").join(" · ")
                    }
                }
            }

            // Which account a new login goes into.
            Column {
                visible: !root.updating && root.accounts.length > 1
                width: col.width
                spacing: Look.space.xs

                Label {
                    role: "caption"
                    font.capitalization: Font.AllUppercase
                    font.letterSpacing: 0.3
                    color: Theme.outline
                    text: "Save to"
                }
                Segmented {
                    width: col.width
                    equal: true
                    interactive: true
                    options: root.accounts.map(a => ({
                                icon: (root.sheet?.locked ?? []).includes(a) ? "lock" : "",
                                text: a
                            }))
                    current: root.picked
                    onPicked: i => root.picked = i
                }
                Label {
                    visible: root.accountLocked
                    width: col.width
                    role: "bodySmall"
                    color: Theme.outline
                    elide: Text.ElideRight
                    text: root.account + " is locked: Save asks to unlock it first"
                }
            }

            SheetError {
                text: root.sheet?.error ?? ""
            }

            // Never (quiet, start) | Not now, Save.
            Item {
                width: col.width
                height: Look.control.md

                Label {
                    id: never
                    anchors.left: parent.left
                    anchors.verticalCenter: parent.verticalCenter
                    width: Math.min(implicitWidth, parent.width - buttons.width - Look.space.sm)
                    role: "bodyStrong"
                    color: Theme.primary
                    elide: Text.ElideRight
                    text: "Never for this site"

                    MouseArea {
                        anchors.fill: parent
                        anchors.margins: -Look.space.xs
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.choose("never")
                    }
                }
                Row {
                    id: buttons
                    anchors.right: parent.right
                    spacing: Look.space.sm

                    SheetButton {
                        text: "Not now"
                        onClicked: root.choose("")
                    }
                    SheetButton {
                        kind: "filled"
                        text: root.updating ? "Update" : "Save"
                        onClicked: root.choose(root.updating ? "update" : "save:" + root.account)
                    }
                }
            }
        }
    }
}
