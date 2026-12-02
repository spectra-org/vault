pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../../blocks"
import "../../accounts"
import "../.."

// "Use in apps" (114, VS1): which apps autofill offers this account's
// logins in. One switch per app the vault knows (filled into, added here,
// or named by a rule) with how often this account filled there, a remove
// per app, then "Other apps" (on: every app not switched off; off: only the
// apps switched on) and "Add app…" (a window class, e.g. zen-work). On
// top, the learned suggestions (SG2), each until answered.
//   account: a VaultAccounts.list entry (its `apps`: {others, apps:
//            [{class, on, fills}]})
Rectangle {
    id: root

    property var account: null
    readonly property var scope: account?.apps ?? ({
            others: true,
            apps: []
        })
    readonly property string name: account?.name ?? ""

    function fills(n: int): string {
        return n === 0 ? "never filled" : "filled " + n + "×";
    }

    height: col.height + 2 * Look.space.lg
    radius: Look.radiusNormal
    color: Theme.surface

    Column {
        id: col
        x: Look.space.xl
        y: Look.space.lg
        width: parent.width - 2 * Look.space.xl
        spacing: Look.space.xs

        // SG2: "Use only <account> there?", one per app, until answered.
        Repeater {
            model: root.scope.suggest ?? []

            VaultSuggestBanner {
                required property string modelData
                width: col.width
                account: root.name
                app: modelData
            }
        }
        Item {
            visible: (root.scope.suggest ?? []).length > 0
            width: 1
            height: Look.space.sm
        }
        Label {
            role: "bodyStrong"
            text: "Use in apps"
        }
        Label {
            width: parent.width
            role: "bodySmall"
            color: Theme.onSurfaceVariant
            wrapMode: Text.Wrap
            text: "Autofill offers this account's logins only where it is on. Apps by their window class; nothing else about them is kept."
        }
        Repeater {
            model: root.scope.apps

            Item {
                id: app
                required property var modelData
                width: col.width
                height: Look.control.md

                AccountSwitch {
                    anchors.left: parent.left
                    anchors.right: remove.left
                    anchors.rightMargin: Look.space.sm
                    anchors.verticalCenter: parent.verticalCenter
                    text: app.modelData.class
                    hint: root.fills(app.modelData.fills)
                    checked: app.modelData.on
                    onToggled: VaultAccounts.setScope(root.name, app.modelData.class, !app.modelData.on)
                }
                IconButton {
                    id: remove
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    icon: "close"
                    kind: "plain"
                    size: "sm"
                    accessibleName: "Forget " + app.modelData.class
                    onClicked: VaultAccounts.forgetApp(app.modelData.class)
                }
            }
        }
        AccountSwitch {
            width: parent.width - Look.control.sm - Look.space.sm
            text: "Other apps"
            hint: root.scope.others ? "on · every app not switched off" : "off · only the apps switched on"
            checked: root.scope.others
            onToggled: VaultAccounts.setScope(root.name, "", !root.scope.others)
        }
        Field {
            id: add
            width: parent.width
            icon: "add"
            placeholder: "Add app… (window class, e.g. zen-work)"
            submitIcon: "check"
            onAccepted: {
                const c = add.text.trim();
                if (c === "")
                    return;
                // Added switched on: a new app shows this account until
                // switched off (with Other apps off it is the way in).
                VaultAccounts.setScope(root.name, c, true);
                add.text = "";
            }
        }
    }
}
