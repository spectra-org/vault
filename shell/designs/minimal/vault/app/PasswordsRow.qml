import QtQuick
import "../../../../core"
import "../.."
import "../../blocks"
import "."

// One item in the Passwords list (PA1): the avatar, the name
// and the user name (or card digits, key type), small marks for a
// passkey, a code and a security warning, and the account's dot.
//   item:     a `library` item
//   selected, accountColor
ListRow {
    id: root

    property var item: null
    property color accountColor: Theme.primary

    implicitHeight: PasswordsLook.row
    radius: Look.radiusNormal
    Accessible.name: item?.name ?? ""

    ItemAvatar {
        id: avatar
        x: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        size: PasswordsLook.rowAvatar
        name: root.item?.name ?? ""
        kind: root.item?.kind ?? "login"
    }
    Column {
        anchors.left: avatar.right
        anchors.leftMargin: Look.space.md
        anchors.right: marks.left
        anchors.rightMargin: Look.space.sm
        anchors.verticalCenter: parent.verticalCenter
        spacing: 2

        Label {
            width: parent.width
            role: "title"
            color: root.fg
            elide: Text.ElideRight
            text: root.item?.name ?? ""
        }
        Label {
            visible: text !== ""
            width: parent.width
            role: "bodySmall"
            color: root.fgVariant
            elide: Text.ElideRight
            text: root.item?.subtitle ?? ""
        }
    }
    Row {
        id: marks
        anchors.right: parent.right
        anchors.rightMargin: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        spacing: Look.space.sm

        Icon {
            visible: (root.item?.passkeys ?? 0) > 0
            anchors.verticalCenter: parent.verticalCenter
            name: "passkey"
            size: Look.icon.sm
            color: Theme.outline
        }
        Icon {
            visible: root.item?.has_totp === true
            anchors.verticalCenter: parent.verticalCenter
            name: "timer"
            size: Look.icon.sm
            color: Theme.outline
        }
        Icon {
            visible: root.item?.weak === true || root.item?.reused === true
            anchors.verticalCenter: parent.verticalCenter
            name: "warning"
            size: Look.icon.sm
            filled: true
            color: Theme.yellow
        }
        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: Look.space.sm
            height: width
            radius: width / 2
            color: root.accountColor
        }
    }
}
