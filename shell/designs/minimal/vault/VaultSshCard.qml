import QtQuick
import QtQuick.Layouts
import "../../../core"
import ".."
import "../blocks"

// The SSH agent asks (105, VS1): which program wants which key, its
// fingerprint and account, the host key when ssh sent one. Allow once,
// allow for 10 minutes, deny. Enter allows, Shift+Enter remembers, Esc
// denies (the window holding it gives it the keyboard).
//   ask: {id, key, account, fingerprint, program, host_key}
//   answered(allow, remember)
Card {
    id: root

    property var ask: null

    signal answered(bool allow, bool remember)

    width: Look.launcherWidth
    level: "normal"
    floating: true
    radius: Look.radiusLarge
    focus: true

    Keys.onPressed: event => {
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            root.answered(true, (event.modifiers & Qt.ShiftModifier) !== 0);
            event.accepted = true;
        } else if (event.key === Qt.Key_Escape) {
            root.answered(false, false);
            event.accepted = true;
        }
    }

    Row {
        Layout.fillWidth: true
        spacing: Look.space.md

        Rectangle {
            width: Look.control.md
            height: Look.control.md
            radius: Look.radiusSmall
            color: Theme.secondaryContainer

            Icon {
                anchors.centerIn: parent
                name: "terminal"
                size: Look.icon.lg
                color: Theme.onSecondaryContainer
            }
        }

        Column {
            width: root.width - 2 * root.padding - Look.control.md - Look.space.md
            spacing: Look.space.xs

            Label {
                width: parent.width
                role: "title"
                elide: Text.ElideRight
                text: (root.ask?.program ?? "A program") + " wants “" + (root.ask?.key ?? "") + "”"
            }
            Label {
                width: parent.width
                role: "bodySmall"
                color: Theme.onSurfaceVariant
                elide: Text.ElideMiddle
                text: [root.ask?.fingerprint, root.ask?.account].filter(s => s).join(" · ")
            }
            Label {
                visible: (root.ask?.host_key ?? "") !== ""
                width: parent.width
                role: "caption"
                color: Theme.outline
                elide: Text.ElideMiddle
                text: "host key " + (root.ask?.host_key ?? "")
            }
        }
    }

    Row {
        Layout.alignment: Qt.AlignRight
        spacing: Look.space.sm

        Button {
            kind: "tonal"
            text: "Deny"
            onClicked: root.answered(false, false)
        }
        Button {
            kind: "tonal"
            text: "10 min"
            onClicked: root.answered(true, true)
        }
        Button {
            kind: "filled"
            text: "Allow"
            onClicked: root.answered(true, false)
        }
    }
}
