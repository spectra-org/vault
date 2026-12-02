pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import "../app"
import "../../../../modules/vault/passwords.js" as P
import ".."

// One login in the autofill bubble (AF1): its avatar, name and user name,
// the account's dot, and a key hint on the first row.
//   modelData: the item row; hint: the key shown at the end ("" none)
ListRow {
    id: row

    required property var modelData
    required property int index
    property string hint: ""

    implicitHeight: VaultLook.row
    radius: Look.radiusSmall
    Accessible.name: modelData.name

    ItemAvatar {
        id: av
        x: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        size: VaultLook.rowIcon
        name: row.modelData.name
    }
    Column {
        anchors.left: av.right
        anchors.leftMargin: Look.space.md
        anchors.right: accountDot.left
        anchors.rightMargin: Look.space.sm
        anchors.verticalCenter: parent.verticalCenter

        Label {
            width: parent.width
            role: "bodyStrong"
            color: row.fg
            elide: Text.ElideRight
            text: row.modelData.name
        }
        Label {
            width: parent.width
            role: "bodySmall"
            color: row.fgVariant
            elide: Text.ElideRight
            text: row.modelData.subtitle
        }
    }
    // The account's dot (as the Passwords list).
    Rectangle {
        id: accountDot
        anchors.right: hintKey.visible ? hintKey.left : parent.right
        anchors.rightMargin: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        width: Look.space.sm
        height: width
        radius: width / 2
        color: Theme.accents[P.hue(row.modelData.account, Theme.accents.length)] ?? Theme.primary
    }
    Kbd {
        id: hintKey
        visible: text !== ""
        anchors.right: parent.right
        anchors.rightMargin: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        text: row.hint
    }
}
