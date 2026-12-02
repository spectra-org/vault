pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../../../../modules/vault/passwords.js" as P
import "../.."
import "../../blocks"
import "."

// The Passwords sidebar (PA1; SB1's section headers as music
// and calendar): New login (and a new note), the categories with their
// counts (Security as a badge; empty ones but All, Passwords and Deleted
// hide), the accounts (a lock while locked), folders and collections, and
// at the foot Accounts (the accounts page) and the sync state.
Surface {
    id: side

    radius: Look.radiusInside(Look.radiusLarge)
    level: "high"
    bordered: false

    readonly property var shownCategories: P.categories.filter(c => ["all", "passwords", "deleted"].includes(c.id) || (Passwords.counts[c.id] ?? 0) > 0)
    readonly property var lastSync: Math.max(0, ...Passwords.accounts.map(a => a.synced ?? 0))

    function ago(secs: real): string {
        if (secs <= 0)
            return "Not synced yet";
        const m = Math.round((Date.now() / 1000 - secs) / 60);
        return m < 1 ? "Synced just now" : m < 60 ? "Synced " + m + " min ago" : "Synced " + Math.round(m / 60) + " h ago";
    }

    component Section: Item {
        id: sec
        property string text: ""
        width: parent?.width ?? 0
        height: Look.control.md
        Rectangle {
            width: parent.width
            height: Look.stroke.hairline
            color: Look.surfaceColor("highest")
        }
        Label {
            x: Look.space.md
            anchors.verticalCenter: parent.verticalCenter
            role: "label"
            color: Theme.onSurfaceVariant
            font.capitalization: Font.AllUppercase
            font.letterSpacing: 0.5
            text: sec.text
        }
    }
    component Entry: ListRow {
        id: entry
        property string icon: ""
        property string text: ""
        property string count: ""
        property bool badge: false
        property color dot: "transparent"
        property bool locked: false
        width: parent?.width ?? 0
        implicitHeight: Look.control.md
        radius: Look.radiusSmall
        Accessible.name: text

        Icon {
            id: entryIcon
            visible: entry.icon !== ""
            x: Look.space.md
            anchors.verticalCenter: parent.verticalCenter
            name: entry.icon
            size: Look.icon.md
            color: entry.fgVariant
        }
        Rectangle {
            visible: entry.icon === ""
            x: Look.space.md + 2
            anchors.verticalCenter: parent.verticalCenter
            width: Look.icon.sm
            height: width
            radius: width / 2
            color: entry.dot
        }
        Label {
            anchors.left: parent.left
            anchors.leftMargin: Look.space.md + Look.icon.md + Look.space.md
            anchors.right: end.left
            anchors.rightMargin: Look.space.sm
            anchors.verticalCenter: parent.verticalCenter
            role: "bodyStrong"
            color: entry.fg
            elide: Text.ElideRight
            text: entry.text
        }
        Item {
            id: end
            anchors.right: parent.right
            anchors.rightMargin: Look.space.md
            anchors.verticalCenter: parent.verticalCenter
            width: Math.max(countLabel.implicitWidth, badgeDot.width, lockIcon.width)
            height: Look.icon.md

            Label {
                id: countLabel
                visible: !entry.badge && !entry.locked
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                role: "bodySmall"
                tabular: true
                color: Theme.outline
                text: entry.count
            }
            Rectangle {
                id: badgeDot
                visible: entry.badge
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                width: Math.max(Look.icon.md, badgeText.implicitWidth + Look.space.sm)
                height: Look.icon.md
                radius: height / 2
                color: Theme.yellow

                Label {
                    id: badgeText
                    anchors.centerIn: parent
                    role: "label"
                    color: Look.onColour(Theme.yellow)
                    text: entry.count
                }
            }
            Icon {
                id: lockIcon
                visible: entry.locked
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                name: "lock"
                size: Look.icon.sm
                color: Theme.outline
            }
        }
    }

    Row {
        id: newRow
        x: Look.space.md
        y: Look.space.md
        width: parent.width - 2 * Look.space.md
        spacing: Look.space.sm

        Button {
            width: parent.width - noteButton.width - parent.spacing
            icon: "add"
            text: "New login"
            enabled: Passwords.anyUnlocked && !Passwords.private_
            opacity: enabled ? 1 : Look.stateLayer.disabled
            onClicked: Passwords.startNew("login")
        }
        IconButton {
            id: noteButton
            icon: "note_add"
            accessibleName: "New note"
            enabled: Passwords.anyUnlocked && !Passwords.private_
            opacity: enabled ? 1 : Look.stateLayer.disabled
            onClicked: Passwords.startNew("note")
        }
    }

    StyledFlickable {
        id: flick
        anchors.top: newRow.bottom
        anchors.topMargin: Look.space.sm
        anchors.bottom: foot.top
        anchors.bottomMargin: Look.space.xs
        x: Look.space.sm
        width: parent.width - 2 * Look.space.sm
        contentHeight: entries.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height
        clip: true

        Column {
            id: entries
            width: flick.width
            spacing: 2

            Repeater {
                model: side.shownCategories

                Entry {
                    required property var modelData
                    icon: modelData.icon
                    text: modelData.text
                    count: String(Passwords.counts[modelData.id] ?? 0)
                    badge: modelData.id === "security" && (Passwords.counts.security ?? 0) > 0
                    selected: Passwords.category === modelData.id && Passwords.account === "" && Passwords.folder === ""
                    onClicked: Passwords.show(modelData.id)
                }
            }

            Item {
                width: 1
                height: Look.space.sm
            }
            Section {
                text: "Accounts"
            }
            Repeater {
                model: Passwords.accounts

                Entry {
                    required property var modelData
                    text: modelData.name
                    dot: Theme.accents[P.hue(modelData.name, Theme.accents.length)] ?? Theme.primary
                    locked: modelData.status !== "unlocked"
                    count: String(modelData.items ?? 0)
                    selected: Passwords.account === modelData.name
                    onClicked: Passwords.showAccount(modelData.name)
                }
            }

            Item {
                visible: Passwords.groups.length > 0
                width: 1
                height: Look.space.sm
            }
            Section {
                visible: Passwords.groups.length > 0
                text: "Folders"
            }
            Repeater {
                model: Passwords.groups

                Entry {
                    required property var modelData
                    icon: modelData.kind === "collection" ? "folder_shared" : "folder"
                    text: modelData.name
                    count: String(Passwords.items.filter(i => !i.deleted && (i.folder === modelData.id || (i.collections ?? []).includes(modelData.id))).length)
                    selected: Passwords.folder === modelData.id
                    onClicked: Passwords.showFolder(modelData.id)
                }
            }
        }
    }

    Item {
        id: foot
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Look.space.sm
        x: Look.space.sm
        width: parent.width - 2 * Look.space.sm
        height: Look.control.md

        Entry {
            width: parent.width
            icon: "manage_accounts"
            text: "Accounts"
            count: ""
            selected: PasswordsApp.page === "accounts"
            onClicked: PasswordsApp.page = PasswordsApp.page === "accounts" ? "" : "accounts"
        }
        Row {
            anchors.right: parent.right
            anchors.rightMargin: Look.space.md
            anchors.verticalCenter: parent.verticalCenter
            spacing: Look.space.xs

            Icon {
                anchors.verticalCenter: parent.verticalCenter
                name: Passwords.connected ? "cloud_done" : "cloud_off"
                size: Look.icon.sm
                color: Theme.onSurfaceVariant
            }
            Label {
                anchors.verticalCenter: parent.verticalCenter
                role: "caption"
                color: Theme.onSurfaceVariant
                text: Passwords.connected ? side.ago(side.lastSync).replace("Synced ", "") : "Offline"
            }
        }
    }
}
