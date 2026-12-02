import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../.."
import "../../blocks"

// One field of the editor (PD1 edit): its label above, the
// field holding the draft's `key`. Only what is typed changes the draft
// (textEdited), and the draft shows in the field while it has no focus
// (a secret that arrives later, the generator's "Use this").
//   key, label, placeholder, icon, password (hidden typing; the eye shows it)
//   trailing: items at the field's end
Column {
    id: root

    property string key: ""
    property string label: ""
    property string placeholder: ""
    property string icon: ""
    property bool password: false
    property bool reveal: false
    readonly property alias field: field
    default property alias trailing: tail.data

    spacing: Look.space.xs

    function focusField(): void {
        field.forceActiveFocus();
    }

    Label {
        x: Look.space.lg
        role: "label"
        color: Theme.onSurfaceVariant
        text: root.label
    }
    Item {
        width: root.width
        height: Look.control.lg

        Field {
            id: field
            anchors.left: parent.left
            anchors.right: tail.left
            anchors.rightMargin: tail.width > 0 ? Look.space.sm : 0
            icon: root.icon
            placeholder: root.placeholder
            password: root.password && !root.reveal
            fill: Look.surfaceColor("normal")
            Component.onCompleted: text = Passwords.draft?.[root.key] ?? ""
            Binding {
                target: field
                property: "text"
                value: Passwords.draft?.[root.key] ?? ""
                when: !field.focused
                restoreMode: Binding.RestoreNone
            }
            Connections {
                target: field.input
                function onTextEdited(): void {
                    Passwords.setDraft(root.key, field.text);
                }
            }
        }
        Row {
            id: tail
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            spacing: Look.space.xs
        }
    }
}
