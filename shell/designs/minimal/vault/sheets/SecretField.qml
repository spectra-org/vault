import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../blocks/wordkeys.js" as WordKeys

// The master password (or a PIN) on a sheet: text field I1's
// frame (FieldFrame) with a hidden TextInput, the eye to show what is
// typed, and an optional link at the end ("Master password" / "PIN").
// What is typed goes to the service once (take()) and is cleared then;
// never logged.
//   icon, placeholder, error, link (its words, "" none), fill
//   take(): the typed text, the field cleared
//   accepted(), linkClicked()
FocusScope {
    id: root

    property string icon: "password"
    property string placeholder: ""
    property bool error: false
    property string link: ""
    // The pill's colour (on a raised surface, a higher one).
    property color fill: Theme.surfaceContainerHigh
    property bool shown: false
    readonly property bool empty: input.length === 0
    readonly property alias input: input

    signal accepted
    signal linkClicked

    implicitWidth: Look.fieldWidth
    implicitHeight: Look.control.lg

    function take(): string {
        const s = input.text;
        input.clear();
        root.shown = false;
        return s;
    }

    FieldFrame {
        anchors.fill: parent
        focus: true
        icon: root.icon
        error: root.error
        focused: input.activeFocus
        fill: root.fill

        trailing: [
            Item {
                visible: root.link !== ""
                anchors.verticalCenter: parent.verticalCenter
                width: linkLabel.implicitWidth + Look.space.sm
                height: Look.control.sm

                Label {
                    id: linkLabel
                    anchors.verticalCenter: parent.verticalCenter
                    role: "bodyStrong"
                    color: Theme.primary
                    text: root.link
                }
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.linkClicked()
                }
            },
            IconButton {
                anchors.verticalCenter: parent.verticalCenter
                size: "sm"
                kind: "plain"
                icon: root.shown ? "visibility_off" : "visibility"
                accessibleName: root.shown ? "Hide" : "Show"
                activeFocusOnTab: false
                onClicked: root.shown = !root.shown
            }
        ]

        TextInput {
            id: input
            focus: true
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            clip: true
            color: Theme.onSurface
            selectionColor: Theme.primary
            selectedTextColor: Theme.onPrimary
            font.family: Look.fontFamily
            font.pixelSize: Look.type.input.size
            font.weight: Look.type.input.weight
            font.variableAxes: ({
                    "wght": Look.type.input.weight
                })
            echoMode: root.shown ? TextInput.Normal : TextInput.Password
            passwordCharacter: "●"
            // No input method (it would see the password), no undo history.
            inputMethodHints: Qt.ImhSensitiveData | Qt.ImhNoPredictiveText | Qt.ImhHiddenText
            persistentSelection: false
            onAccepted: root.accepted()
            Keys.onPressed: event => WordKeys.handle(input, event)

            Text {
                anchors.fill: parent
                verticalAlignment: Text.AlignVCenter
                visible: input.length === 0 && !input.preeditText
                text: root.placeholder
                textFormat: Text.PlainText
                color: Theme.outline
                font: input.font
                elide: Text.ElideRight
            }
        }
    }
}
