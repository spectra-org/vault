pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// The bubble's question before a login fills on a page it is not for
// (picked from "Other logins…"): "Fill the <login's host> login on
// <page>?", then Fill (Enter), Fill and remember (adds the page to the
// login), Cancel (Esc). The bubble keeps the keyboard; ↑/↓ move.
//   confirm: the sheet's `confirm`; current: the row picked
//   picked(i): 0 Fill, 1 remember (when offered), last Cancel
Column {
    id: root

    property var confirm: null
    property int current: 0
    readonly property var actions: (confirm?.remember ?? false) ? ["cross", "cross_remember", "cancel"] : ["cross", "cancel"]
    signal picked(int i)

    spacing: 2

    Label {
        x: Look.space.md
        width: root.width - 2 * Look.space.md
        topPadding: Look.space.xs
        bottomPadding: Look.space.sm
        role: "body"
        wrapMode: Text.Wrap
        text: {
            const c = root.confirm ?? {};
            const what = (c.from ?? "") !== "" ? "the " + c.from + " login" : (c.name ?? "this login");
            const where = (c.to ?? "") !== "" ? "on " + c.to : "here";
            return "Fill " + what + " " + where + "?";
        }
    }
    Repeater {
        model: root.actions

        ListRow {
            id: act
            required property string modelData
            required property int index
            readonly property string text: modelData === "cross" ? "Fill" : modelData === "cross_remember" ? "Fill and remember for this site" : "Cancel"
            width: root.width
            implicitHeight: Look.control.md
            radius: Look.radiusSmall
            selected: root.current === index
            Accessible.name: text
            onClicked: root.picked(index)

            Icon {
                id: actIcon
                x: Look.space.md
                anchors.verticalCenter: parent.verticalCenter
                name: act.modelData === "cross" ? "passkey" : act.modelData === "cross_remember" ? "add_link" : "close"
                size: Look.icon.md
                color: act.modelData === "cancel" ? act.fgVariant : Theme.primary
            }
            Label {
                anchors.left: actIcon.right
                anchors.leftMargin: Look.space.md
                anchors.right: key.left
                anchors.rightMargin: Look.space.sm
                anchors.verticalCenter: parent.verticalCenter
                role: act.modelData === "cancel" ? "body" : "bodyStrong"
                color: act.modelData === "cancel" ? act.fgVariant : act.fg
                elide: Text.ElideRight
                text: act.text
            }
            Kbd {
                id: key
                visible: act.modelData !== "cross_remember"
                anchors.right: parent.right
                anchors.rightMargin: Look.space.md
                anchors.verticalCenter: parent.verticalCenter
                text: act.modelData === "cross" ? "↵" : "Esc"
            }
        }
    }
}
