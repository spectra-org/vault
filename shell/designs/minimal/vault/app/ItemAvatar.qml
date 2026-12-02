import QtQuick
import "../../../../core"
import "../../../../modules/vault/passwords.js" as P
import "../.."
import "../../blocks"

// An item's avatar: its first letter on a rounded square in
// a palette colour picked by the name (the same item, the same colour).
// Glyph instead of a letter for notes, cards, identities and SSH keys.
//   name, kind, size
Rectangle {
    id: root

    property string name: ""
    property string kind: "login"
    property int size: Look.control.md

    readonly property var glyphs: ({
            note: "sticky_note_2",
            card: "credit_card",
            identity: "badge",
            ssh_key: "terminal"
        })
    readonly property string glyph: glyphs[kind] ?? ""

    width: size
    height: size
    radius: Math.round(size * 0.3)
    color: Theme.accents[P.hue(name, Theme.accents.length)] ?? Theme.primary

    Label {
        visible: root.glyph === ""
        anchors.centerIn: parent
        role: root.size >= Look.control.lg ? "headlineLarge" : "title"
        color: Look.onColour(root.color)
        text: P.monogram(root.name)
    }
    Icon {
        visible: root.glyph !== ""
        anchors.centerIn: parent
        name: root.glyph
        size: root.size >= Look.control.lg ? Look.icon.xl : Look.icon.md
        filled: true
        color: Look.onColour(root.color)
    }
}
