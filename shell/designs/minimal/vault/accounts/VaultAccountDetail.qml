pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../../blocks"
import "../../accounts"
import "../.."
import ".."
import "../sheets"

// The selected vault account (the accounts kit's pieces):
// its problem first (Sign in needed: Sign in), then the facts (server,
// email, state, last sync, PIN, keyring), Lock or Unlock and Sync now in
// the header, and at the foot Sign out (forgets the local copy, keys and
// PIN) or Remove (an account added here). The PIN switch sets a PIN (typed
// here, in the sheets app) or clears it; the account must be unlocked.
// Below: which apps see the account ("Use in apps", 114).
//   account: a VaultAccounts.list entry
//   pinOpen: start with the PIN entry open
//   signInAgain(), pinClosed()
Item {
    id: root

    property var account: null
    property bool pinOpen: false
    signal signInAgain
    signal pinClosed

    readonly property var a: account ?? ({})
    readonly property bool unlocked: a.lock === "unlocked"
    readonly property bool signIn: VaultAccounts.needsSignIn(a)
    readonly property bool managed: a.source === "config"
    property bool entering: pinOpen
    onPinOpenChanged: entering = pinOpen
    readonly property var note: VaultAccounts.note

    function closePin(): void {
        entering = false;
        pinField.take();
        root.pinClosed();
    }
    Connections {
        target: SheetsLink
        function onDone(op: string, note: string) {
            if (op === "pin" && root.entering)
                root.closePin();
        }
    }

    StyledFlickable {
        id: flick
        anchors.top: parent.top
        anchors.bottom: foot.top
        anchors.bottomMargin: Look.space.md
        width: parent.width
        contentHeight: col.height
        clip: true

        Column {
            id: col
            width: flick.width
            spacing: Look.space.lg

            AccountDetailHeader {
                width: parent.width
                account: root.a
                icon: VaultAccounts.kindIcon(root.a.kind ?? "")
                subtitle: VaultAccounts.serverName(root.a) + (root.a.server ? " · " + root.a.server : "")

                Button {
                    visible: root.unlocked
                    kind: "tonal"
                    size: "sm"
                    icon: "sync"
                    text: "Sync now"
                    onClicked: VaultAccounts.sync()
                }
                Button {
                    visible: !root.signIn
                    kind: "tonal"
                    size: "sm"
                    icon: root.unlocked ? "lock" : "lock_open"
                    text: root.unlocked ? "Lock" : "Unlock"
                    onClicked: root.unlocked ? VaultAccounts.lock(root.a.name) : VaultAccounts.unlock(root.a.name)
                }
            }

            AccountBanner {
                visible: root.signIn
                width: parent.width
                text: "Sign in needed: this account has no keys here yet (never signed in, or signed out)."
                fixIcon: "login"
                fixText: "Sign in"
                onFix: root.signInAgain()
            }

            Rectangle {
                width: parent.width
                height: facts.height + 2 * Look.space.lg
                radius: Look.radiusNormal
                color: Theme.surface

                AccountFacts {
                    id: facts
                    x: Look.space.xl
                    y: Look.space.lg
                    width: parent.width - 2 * Look.space.xl
                    keyWidth: VaultLook.accountKey
                    facts: [["Server", root.a.url || root.a.server || "hidden while sharing", root.managed], ["Email", root.a.email || "hidden while sharing", root.managed], ["State", root.signIn ? "sign-in needed" : root.unlocked ? "unlocked" : "locked" + (root.a.pin ? " · PIN or master password" : "")], ["Last sync", (root.a.synced ? VaultAccounts.ago(root.a.synced) : "never") + (root.unlocked ? " · " + (root.a.items ?? 0) + " items" : "")], ["Keyring", root.a.keyring ? "on · unlocks at login" : "off · unlock with the master password or PIN"], ["From", root.managed ? "Declared in " + (root.a.managed_by || "vault.toml") + " (change it there)" : "Added in the app", root.managed]]
                }
            }

            AccountSwitch {
                width: parent.width
                enabled: root.unlocked
                text: "PIN unlock"
                hint: root.a.pin ? "on" : root.unlocked ? "off · unlock with a short PIN" : "unlock the account to change it"
                checked: root.a.pin === true || root.entering
                onToggled: {
                    if (root.a.pin === true)
                        VaultAccounts.setPin(root.a.name, "");
                    else if (root.entering)
                        root.closePin();
                    else
                        root.entering = true;
                }
            }
            Item {
                visible: root.a.pin === true && root.unlocked && !root.entering
                width: changeLabel.implicitWidth
                height: changeLabel.implicitHeight

                Label {
                    id: changeLabel
                    role: "bodyStrong"
                    color: Theme.primary
                    text: "Change the PIN"
                }
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.PointingHandCursor
                    onClicked: root.entering = true
                }
            }
            Row {
                visible: root.entering && root.unlocked
                width: parent.width
                spacing: Look.space.sm

                SecretField {
                    id: pinField
                    width: parent.width - setButton.width - cancelButton.width - 2 * Look.space.sm
                    icon: "pin"
                    placeholder: "New PIN for " + (root.a.name ?? "")
                    fill: Theme.surfaceContainerHighest
                    error: root.note?.op === "pin" && root.note.error !== ""
                    onAccepted: setButton.clicked()
                    onVisibleChanged: if (visible)
                        input.forceActiveFocus()
                }
                Button {
                    id: cancelButton
                    anchors.verticalCenter: parent.verticalCenter
                    kind: "tonal"
                    text: "Cancel"
                    onClicked: root.closePin()
                }
                Button {
                    id: setButton
                    anchors.verticalCenter: parent.verticalCenter
                    text: "Set PIN"
                    enabled: !pinField.empty
                    onClicked: {
                        const p = pinField.take();
                        if (p !== "")
                            VaultAccounts.setPin(root.a.name, p);
                    }
                }
            }
            Label {
                visible: (root.note?.error ?? "") !== ""
                width: parent.width
                role: "body"
                wrapMode: Text.Wrap
                color: Theme.error
                text: root.note?.error ?? ""
            }
            VaultAccountApps {
                visible: !root.signIn
                width: parent.width
                account: root.a
            }
        }
    }

    Row {
        id: foot
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        spacing: Look.space.sm

        Button {
            visible: !root.managed
            kind: "tonal"
            icon: "delete"
            text: "Remove"
            onClicked: VaultAccounts.remove(root.a.name)
        }
        SheetButton {
            visible: !root.signIn
            kind: "danger"
            icon: "logout"
            text: "Sign out"
            onClicked: VaultAccounts.logout(root.a.name)
        }
    }
}
