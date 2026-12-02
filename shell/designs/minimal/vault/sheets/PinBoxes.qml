pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../blocks/wordkeys.js" as WordKeys

// A PIN as boxes (VK1): one box per character, a dot in each typed one,
// the next one ringed. The field is always six boxes wide: a longer PIN
// scrolls the row by whole boxes so the newest stay in view and the older
// ones clip at the left edge (like Caelestia's lock field), so the field
// never grows past the design. A hidden TextInput takes the keys; take()
// hands the PIN over once and clears it. Never logged.
//   error: the boxes ringed in error
//   take(), accepted()
FocusScope {
    id: root

    property bool error: false
    readonly property int count: Math.min(input.maximumLength, Math.max(VaultLook.pinBoxes, input.length + 1))
    readonly property bool empty: input.length === 0
    readonly property alias input: input
    readonly property int step: VaultLook.pinBox.w + Look.space.sm

    signal accepted

    implicitWidth: VaultLook.pinBoxes * step - Look.space.sm
    implicitHeight: VaultLook.pinBox.h
    width: implicitWidth
    height: implicitHeight
    clip: true

    function take(): string {
        const s = input.text;
        input.clear();
        return s;
    }

    TextInput {
        id: input
        focus: true
        width: 0
        height: 0
        opacity: 0
        echoMode: TextInput.Password
        maximumLength: 32
        inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhHiddenText
        onAccepted: root.accepted()
        Keys.onPressed: event => WordKeys.handle(input, event)
    }
    MouseArea {
        anchors.fill: parent
        cursorShape: Qt.IBeamCursor
        onClicked: input.forceActiveFocus()
    }

    Row {
        // Right-aligned once the boxes outrun the field: the newest in view.
        x: Math.min(0, root.width - width)
        spacing: Look.space.sm

        Behavior on x {
            SmallAnim {}
        }

        Repeater {
            model: root.count

            Rectangle {
                id: box
                required property int index
                readonly property bool filled: index < input.length
                readonly property bool next: input.activeFocus && (index === input.length || (index === root.count - 1 && input.length >= root.count))
                width: VaultLook.pinBox.w
                height: VaultLook.pinBox.h
                radius: Look.radiusSmall + Look.space.xs / 2
                color: Theme.surfaceContainerHigh
                border.width: (box.next || root.error) ? Look.stroke.ring : 0
                border.color: root.error ? Theme.error : Theme.primary

                Rectangle {
                    visible: box.filled
                    anchors.centerIn: parent
                    width: Look.space.md
                    height: width
                    radius: width / 2
                    color: Theme.onSurface
                }
                // The caret in the next box.
                Rectangle {
                    visible: box.next && !box.filled
                    anchors.centerIn: parent
                    width: Look.stroke.ring
                    height: Look.icon.md - Look.stroke.ring
                    color: Theme.primary

                    SequentialAnimation on opacity {
                        running: box.next
                        loops: Animation.Infinite
                        NumberAnimation {
                            to: 0
                            duration: 500
                        }
                        NumberAnimation {
                            to: 1
                            duration: 500
                        }
                    }
                }
            }
        }
    }
}
