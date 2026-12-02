pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../../../../modules/vault/passwords.js" as P
import "../.."
import "../../blocks"
import "."

// The Passwords list (PA1's middle column): the filter's
// title and count, a line per locked account (Unlock: the vault's own
// unlock sheet, VK1), the items. Empty states: nothing unlocked, no
// match, an empty category.
Surface {
    id: root

    radius: Look.radiusInside(Look.radiusLarge)
    level: "high"
    bordered: false

    readonly property var locked: Passwords.accounts.filter(a => a.status !== "unlocked" && (Passwords.account === "" || a.name === Passwords.account))

    function accountColor(name: string): color {
        return Theme.accents[P.hue(name, Theme.accents.length)] ?? Theme.primary;
    }
    function scrollTo(id: string): void {
        const i = Passwords.list.findIndex(x => x.id === id);
        if (i >= 0)
            view.positionViewAtIndex(i, ListView.Contain);
    }

    Item {
        id: head
        x: Look.space.sm
        y: Look.space.sm
        width: parent.width - 2 * Look.space.sm
        height: Look.control.md

        Label {
            x: Look.space.md
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width - count.width - 3 * Look.space.md
            role: "title"
            elide: Text.ElideRight
            text: Passwords.title
        }
        Label {
            id: count
            anchors.right: parent.right
            anchors.rightMargin: Look.space.md
            anchors.verticalCenter: parent.verticalCenter
            role: "bodySmall"
            color: Theme.onSurfaceVariant
            text: Passwords.list.length + (Passwords.query !== "" ? " found" : "")
        }
    }

    Column {
        id: lockedRows
        anchors.top: head.bottom
        anchors.topMargin: Look.space.xs
        x: Look.space.sm
        width: parent.width - 2 * Look.space.sm
        spacing: Look.space.xs

        Repeater {
            model: root.locked

            Rectangle {
                id: lockRow
                required property var modelData
                width: lockedRows.width
                height: Look.control.lg + Look.space.md
                radius: Look.radiusNormal
                color: Look.surfaceColor("normal")

                Icon {
                    id: lockIcon
                    x: Look.space.md
                    anchors.verticalCenter: parent.verticalCenter
                    name: "lock"
                    size: Look.icon.lg
                    color: Theme.onSurfaceVariant
                }
                Column {
                    anchors.left: lockIcon.right
                    anchors.leftMargin: Look.space.md
                    anchors.right: unlockButton.left
                    anchors.rightMargin: Look.space.sm
                    anchors.verticalCenter: parent.verticalCenter

                    Label {
                        width: parent.width
                        role: "bodyStrong"
                        elide: Text.ElideRight
                        text: lockRow.modelData.name + (lockRow.modelData.login === "needed" ? " needs a sign-in" : " is locked")
                    }
                    Label {
                        width: parent.width
                        role: "bodySmall"
                        color: Theme.onSurfaceVariant
                        elide: Text.ElideRight
                        text: lockRow.modelData.login === "needed" ? "Sign in on the accounts page" : "Unlock to see its items"
                    }
                }
                Button {
                    id: unlockButton
                    anchors.right: parent.right
                    anchors.rightMargin: Look.space.sm
                    anchors.verticalCenter: parent.verticalCenter
                    size: "sm"
                    kind: "tonal"
                    text: lockRow.modelData.login === "needed" ? "Accounts" : "Unlock"
                    onClicked: {
                        if (lockRow.modelData.login === "needed")
                            PasswordsApp.page = "accounts";
                        else
                            Passwords.unlock(lockRow.modelData.name);
                    }
                }
            }
        }
    }

    StyledListView {
        id: view
        anchors.top: lockedRows.bottom
        anchors.topMargin: root.locked.length > 0 ? Look.space.sm : Look.space.xs
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Look.space.sm
        x: Look.space.sm
        width: parent.width - 2 * Look.space.sm
        clip: true
        spacing: 2
        boundsBehavior: Flickable.StopAtBounds
        model: Passwords.list

        delegate: PasswordsRow {
            required property var modelData
            width: view.width
            item: modelData
            selected: modelData.id === Passwords.selected
            accountColor: root.accountColor(modelData.account)
            onClicked: Passwords.select(modelData.id)
        }
    }

    Column {
        visible: Passwords.list.length === 0
        anchors.centerIn: view
        width: view.width - 2 * Look.space.xl
        spacing: Look.space.sm

        Icon {
            anchors.horizontalCenter: parent.horizontalCenter
            name: !Passwords.anyUnlocked ? "lock" : Passwords.query !== "" ? "search_off" : "inbox"
            size: Look.icon.xl
            color: Theme.outline
        }
        Label {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            role: "title"
            wrapMode: Text.WordWrap
            text: !Passwords.anyUnlocked ? "Nothing unlocked" : Passwords.query !== "" ? "No match for “" + Passwords.query + "”" : "Nothing here"
        }
    }
}
