pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../.."
import "../../blocks"
import "."

// The password generator (PD1's popover at the password
// field): the service makes it (the OS's random source, the EFF word list);
// a new one on every change. Words | Characters | PIN, the length, the
// switches, the strength bar from its bits. "Use this" puts it in the
// draft. Nothing here is kept after it closes.
//   closed()
Surface {
    id: root

    property string kind: "words"
    property int length: 5
    property bool capitalize: true
    property bool number: true
    property bool symbols: true
    property string value: ""
    property int bits: 0
    property string req: ""

    signal closed

    readonly property var range: kind === "words" ? [3, 10] : kind === "pin" ? [4, 12] : [12, 64]

    function again(): void {
        req = Passwords.generate({
            kind: kind,
            length: length,
            capitalize: capitalize,
            number: number,
            symbols: symbols,
            separator: "-"
        });
    }
    function setKind(k: string): void {
        kind = k;
        length = k === "words" ? 5 : k === "pin" ? 6 : 20;
        again();
    }

    Component.onCompleted: {
        // The gallery shows a made-up one.
        const g = Passwords.fake?.generated;
        if (g) {
            value = g.value;
            bits = g.bits;
        } else {
            again();
        }
    }
    Component.onDestruction: value = ""

    Connections {
        target: Passwords
        function onGenerated(req: string, value: string, bits: int): void {
            if (req === root.req) {
                root.value = value;
                root.bits = bits;
            }
        }
    }

    width: PasswordsLook.generator
    implicitHeight: col.implicitHeight + 2 * Look.space.lg
    radius: Look.radiusNormal
    level: "high"
    floating: true

    MouseArea {
        anchors.fill: parent
    }

    Column {
        id: col
        x: Look.space.lg
        y: Look.space.lg
        width: parent.width - 2 * Look.space.lg
        spacing: Look.space.md

        Item {
            width: parent.width
            height: Look.control.sm

            Label {
                anchors.verticalCenter: parent.verticalCenter
                role: "title"
                text: "Generate password"
            }
            IconButton {
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                size: "sm"
                kind: "plain"
                icon: "refresh"
                accessibleName: "Another one"
                onClicked: root.again()
            }
        }
        Rectangle {
            width: parent.width
            height: shown.implicitHeight + 2 * Look.space.md
            radius: Look.radiusSmall
            color: Look.surfaceColor("normal")

            Label {
                id: shown
                x: Look.space.md
                anchors.verticalCenter: parent.verticalCenter
                width: parent.width - 2 * Look.space.md
                role: "headline"
                font.family: "monospace"
                wrapMode: Text.WrapAnywhere
                text: root.value
            }
        }
        // The strength: four segments, one per 20 bits up to 80.
        Row {
            width: parent.width
            spacing: Look.space.xs

            Repeater {
                model: 4

                Rectangle {
                    required property int index
                    width: (col.width - 3 * Look.space.xs) / 4
                    height: 6
                    radius: 3
                    color: root.bits >= (index + 1) * 20 ? (root.bits >= 60 ? Theme.green : Theme.yellow) : Look.surfaceColor("normal")
                }
            }
        }
        Label {
            role: "bodySmall"
            color: Theme.onSurfaceVariant
            text: (root.bits >= 75 ? "Very strong" : root.bits >= 60 ? "Strong" : root.bits >= 40 ? "Fair" : "Weak") + " · about " + root.bits + " bits"
        }
        Segmented {
            options: [
                {
                    icon: "",
                    text: "Words"
                },
                {
                    icon: "",
                    text: "Characters"
                },
                {
                    icon: "",
                    text: "PIN"
                }
            ]
            interactive: true
            current: ["words", "characters", "pin"].indexOf(root.kind)
            onPicked: i => root.setKind(["words", "characters", "pin"][i])
        }
        Item {
            width: parent.width
            height: Look.control.sm

            Label {
                anchors.verticalCenter: parent.verticalCenter
                role: "body"
                text: root.kind === "words" ? "Words" : root.kind === "pin" ? "Digits" : "Characters"
            }
            Slider {
                anchors.right: lengthLabel.left
                anchors.rightMargin: Look.space.md
                anchors.verticalCenter: parent.verticalCenter
                width: Look.sliderLength
                orientation: Qt.Horizontal
                thickness: Look.space.md
                height: Look.space.lg
                interactive: true
                value: (root.length - root.range[0]) / (root.range[1] - root.range[0])
                onMoved: v => {
                    const n = Math.round(root.range[0] + v * (root.range[1] - root.range[0]));
                    if (n !== root.length) {
                        root.length = n;
                        root.again();
                    }
                }
            }
            Label {
                id: lengthLabel
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                width: Look.control.sm
                horizontalAlignment: Text.AlignRight
                role: "bodyStrong"
                tabular: true
                text: root.length
            }
        }
        Repeater {
            model: root.kind === "words" ? [["capitalize", "Capitalise one"], ["number", "Add a number"]] : root.kind === "characters" ? [["number", "Numbers"], ["symbols", "Symbols"]] : []

            Item {
                id: opt
                required property var modelData
                width: col.width
                height: Look.control.sm

                Label {
                    anchors.verticalCenter: parent.verticalCenter
                    role: "body"
                    text: opt.modelData[1]
                }
                Switch {
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    checked: root[opt.modelData[0]]
                    accessibleName: opt.modelData[1]
                    onToggled: {
                        root[opt.modelData[0]] = !root[opt.modelData[0]];
                        root.again();
                    }
                }
            }
        }
        Row {
            anchors.right: parent.right
            spacing: Look.space.sm

            Button {
                size: "sm"
                kind: "tonal"
                text: "Cancel"
                onClicked: root.closed()
            }
            Button {
                size: "sm"
                text: "Use this"
                enabled: root.value !== ""
                onClicked: {
                    Passwords.setDraft("password", root.value);
                    root.closed();
                }
            }
        }
    }
}
