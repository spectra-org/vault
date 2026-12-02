pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../../../modules/vault/sheets.js" as S

// SS1, the SSH agent asks: which
// program wants which key, the facts (key, account, fingerprint, program,
// the host key when ssh sent one), a ring counting the seconds down (the
// service denies by itself then), Deny | Allow for this session | Allow
// once. Enter allows once, Shift+Enter for this session (until the vault
// locks), Esc denies.
//   sheet: {id, kind: "ssh", key, account, fingerprint, program, host_key,
//          timeout_s}
//   vault, busy; answered(a): {ok, remember}
FocusScope {
    id: root

    property var sheet: null
    property var vault: null
    property bool busy: false
    // Seconds left (counted here from timeout_s; a fixed value in the gallery).
    property int secondsLeft: sheet?.timeout_s ?? 30
    property bool counting: true

    signal answered(var a)

    width: card.width
    height: card.height

    function answer(allow: bool, remember: bool): void {
        if (!busy)
            root.answered({
                ok: allow,
                remember: remember
            });
    }
    onSheetChanged: if (counting)
        secondsLeft = sheet?.timeout_s ?? 30
    Component.onCompleted: root.forceActiveFocus()

    Timer {
        interval: 1000
        repeat: true
        running: root.counting && root.secondsLeft > 0
        onTriggered: root.secondsLeft--
    }

    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape) {
            root.answer(false, false);
        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            root.answer(true, (event.modifiers & Qt.ShiftModifier) !== 0);
        } else {
            return;
        }
        event.accepted = true;
    }

    SheetCard {
        id: card

        SheetHeader {
            icon: "terminal"
            title: (root.sheet?.program || "A program") + " wants to use " + (root.sheet?.key ?? "")

            Ring {
                size: VaultLook.ring
                thickness: VaultLook.ringStroke
                accent: Theme.yellow
                value: root.secondsLeft / Math.max(1, root.sheet?.timeout_s ?? 30)

                Label {
                    anchors.centerIn: parent
                    role: "label"
                    tabular: true
                    color: Theme.yellow
                    text: root.secondsLeft
                }
            }
        }
        Rectangle {
            width: parent.width
            height: facts.height + 2 * Look.space.md
            radius: Look.radiusNormal
            color: Theme.surface

            Column {
                id: facts
                x: Look.space.lg
                y: Look.space.md
                width: parent.width - 2 * Look.space.lg
                spacing: Look.space.sm

                Repeater {
                    model: [["Key", root.sheet?.key ?? "", "text"], ["Account", root.sheet?.account ?? "", "account"], ["Fingerprint", root.sheet?.fingerprint ?? "", "code"], ["Program", root.sheet?.program || "unknown", "text"], ["Host key", root.sheet?.host_key ?? "", "code"]].filter(f => f[1] !== "")

                    Item {
                        id: fact
                        required property var modelData
                        width: facts.width
                        height: Math.max(keyLabel.implicitHeight, fact.modelData[2] === "account" ? tag.height : valueLabel.implicitHeight)

                        Label {
                            id: keyLabel
                            width: VaultLook.factsKey
                            anchors.verticalCenter: parent.verticalCenter
                            role: "caption"
                            font.weight: Font.Medium
                            font.variableAxes: ({
                                    "wght": Font.Medium
                                })
                            font.capitalization: Font.AllUppercase
                            font.letterSpacing: 0.3
                            color: Theme.outline
                            text: fact.modelData[0]
                        }
                        AccountTag {
                            id: tag
                            visible: fact.modelData[2] === "account"
                            x: VaultLook.factsKey + Look.space.md
                            anchors.verticalCenter: parent.verticalCenter
                            name: fact.modelData[1]
                            tone: S.tone(root.vault, fact.modelData[1])
                        }
                        Label {
                            id: valueLabel
                            visible: fact.modelData[2] !== "account"
                            x: VaultLook.factsKey + Look.space.md
                            width: parent.width - x
                            anchors.verticalCenter: parent.verticalCenter
                            role: fact.modelData[2] === "code" ? "bodySmall" : "body"
                            tabular: fact.modelData[2] === "code"
                            color: fact.modelData[2] === "code" ? Theme.onSurfaceVariant : Theme.onSurface
                            elide: Text.ElideMiddle
                            text: fact.modelData[1]
                        }
                    }
                }
            }
        }
        Item {
            width: parent.width
            height: Look.control.md

            SheetButton {
                anchors.left: parent.left
                kind: "danger"
                text: "Deny"
                onClicked: root.answer(false, false)
            }
            Row {
                anchors.right: parent.right
                spacing: Look.space.sm

                SheetButton {
                    text: "Allow for this session"
                    onClicked: root.answer(true, true)
                }
                SheetButton {
                    kind: "filled"
                    text: "Allow once"
                    onClicked: root.answer(true, false)
                }
            }
        }
    }
}
