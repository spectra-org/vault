import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../../blocks"
import "../.."

// The learned suggestion on the account page (114, SG2): "You always fill
// <account> in <app>. Use only <account> there?" with "Use only <account>"
// and "Dismiss" (never asked again there). Stays until answered.
//   account, app
Rectangle {
    id: root

    property string account: ""
    property string app: ""

    height: Math.max(words.implicitHeight, buttons.height) + 2 * Look.space.md
    radius: Look.radiusNormal
    color: Theme.primaryContainer

    Icon {
        id: sparkle
        x: Look.space.lg
        anchors.verticalCenter: parent.verticalCenter
        name: "auto_awesome"
        size: Look.icon.md
        color: Theme.tertiary
    }
    Label {
        id: words
        anchors.left: sparkle.right
        anchors.leftMargin: Look.space.md
        anchors.right: buttons.left
        anchors.rightMargin: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        role: "body"
        color: Theme.onPrimaryContainer
        wrapMode: Text.Wrap
        text: "You always fill " + root.account + " in " + root.app + ". Use only " + root.account + " there?"
    }
    Row {
        id: buttons
        anchors.right: parent.right
        anchors.rightMargin: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        spacing: Look.space.sm

        Button {
            size: "sm"
            text: "Use only " + root.account
            onClicked: VaultAccounts.answerSuggestion(root.account, root.app, true)
        }
        Button {
            kind: "tonal"
            size: "sm"
            text: "Dismiss"
            onClicked: VaultAccounts.answerSuggestion(root.account, root.app, false)
        }
    }
}
