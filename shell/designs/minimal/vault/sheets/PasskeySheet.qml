pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../../../modules/vault/sheets.js" as S

// PK1, sign in with a passkey: the
// site's question, every matching passkey as a row (user, display name,
// the item, the account's chip), the first selected; with `verify` the PIN
// or master password of the chosen account inline. ↑/↓ choose, Enter
// continues, Esc cancels. None found: says so, one Cancel.
//   sheet:  {id, kind: "passkey", rp, choices: [{id, account, item, user,
//           display}], verify, error}
//   vault:  the service's state (colours, which account has a PIN)
//   busy, later (show the fingerprint reader as a later option, dashed)
//   answered(a): {ok, choice, secret?, method?} or {ok: false}
FocusScope {
    id: root

    property var sheet: null
    property var vault: null
    property bool busy: false
    property bool later: false
    readonly property var choices: sheet?.choices ?? []
    readonly property bool none: choices.length === 0
    property int current: 0
    readonly property var chosen: choices[Math.max(0, Math.min(current, choices.length - 1))] ?? null

    signal answered(var a)

    width: card.width
    height: card.height

    function go(): void {
        if (busy)
            return;
        if (none) {
            cancel();
            return;
        }
        const a = {
            ok: true,
            choice: chosen.id
        };
        if (sheet?.verify === true) {
            const p = verify.proof();
            if (p.secret === "")
                return;
            a.secret = p.secret;
            a.method = p.method;
        }
        root.answered(a);
    }
    function cancel(): void {
        verify.take();
        root.answered({
            ok: false
        });
    }
    function move(d: int): void {
        if (choices.length > 0)
            current = (current + d + choices.length) % choices.length;
    }
    onSheetChanged: {
        if ((sheet?.error ?? "") !== "")
            card.shake();
        focusInput();
    }
    function focusInput(): void {
        if (sheet?.verify === true && !none)
            verify.forceActiveFocus();
        else
            root.forceActiveFocus();
    }
    Component.onCompleted: focusInput()

    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape) {
            root.cancel();
        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            root.go();
        } else if (event.key === Qt.Key_Up) {
            root.move(-1);
        } else if (event.key === Qt.Key_Down) {
            root.move(1);
        } else {
            return;
        }
        event.accepted = true;
    }

    SheetCard {
        id: card

        // Found: the question and the passkeys.
        SheetHeader {
            visible: !root.none
            icon: "passkey"
            title: "Sign in to " + (root.sheet?.rp ?? "") + " with a passkey?"
        }
        SheetList {
            id: list
            visible: !root.none
            width: parent.width

            Repeater {
                model: root.choices

                SheetRow {
                    id: prow
                    required property var modelData
                    required property int index
                    width: list.width
                    radio: true
                    selected: index === root.current
                    name: modelData.user || modelData.display || modelData.item
                    description: [modelData.display !== modelData.user ? modelData.display : "", "item “" + modelData.item + "”"].filter(s => s).join(" · ")
                    onClicked: root.current = index

                    AccountTag {
                        anchors.verticalCenter: parent.verticalCenter
                        name: prow.modelData.account
                        tone: S.tone(root.vault, prow.modelData.account)
                    }
                }
            }
        }
        Item {
            visible: root.later && !root.none
            width: parent.width
            height: Look.control.lg + Look.space.sm

            DashedFrame {}
            Row {
                anchors.left: parent.left
                anchors.leftMargin: Look.space.md
                anchors.verticalCenter: parent.verticalCenter
                spacing: Look.space.md

                Icon {
                    anchors.verticalCenter: parent.verticalCenter
                    name: "fingerprint"
                    size: Look.icon.xl - Look.space.xs
                    color: Theme.outline
                }
                Label {
                    anchors.verticalCenter: parent.verticalCenter
                    role: "bodySmall"
                    color: Theme.outline
                    width: card.column.width - 3 * Look.space.md - Look.icon.xl
                    wrapMode: Text.Wrap
                    text: "Later: touch the fingerprint reader to continue (fprintd). Not built."
                }
            }
        }
        SheetVerify {
            id: verify
            visible: root.sheet?.verify === true && !root.none
            width: parent.width
            account: root.chosen?.account ?? ""
            pin: S.accountOf(root.vault, account)?.pin === true
            error: (root.sheet?.error ?? "") !== ""
            onAccepted: root.go()
        }
        SheetError {
            width: parent.width
            text: root.sheet?.error ?? ""
        }

        // None found.
        SheetTile {
            visible: root.none
            anchors.horizontalCenter: parent.horizontalCenter
            icon: "key_off"
        }
        Label {
            visible: root.none
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            role: "headline"
            wrapMode: Text.Wrap
            text: "No passkey for " + (root.sheet?.rp ?? "") + " in your vault"
        }
        Label {
            visible: root.none
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            role: "body"
            paragraph: true
            color: Theme.onSurfaceVariant
            wrapMode: Text.Wrap
            text: "Searched " + root.searched() + ". Sign in another way on the site, or save a passkey there next time."
        }
        SheetButton {
            visible: root.none
            width: parent.width
            kind: "filled"
            text: "Cancel"
            onClicked: root.cancel()
        }

        Row {
            visible: !root.none
            anchors.right: parent.right
            spacing: Look.space.sm

            SheetButton {
                text: "Cancel"
                onClicked: root.cancel()
            }
            SheetButton {
                kind: "filled"
                enabled: !root.busy
                text: root.busy ? "Signing in…" : "Continue"
                onClicked: root.go()
            }
        }
    }

    // "personal and work": the unlocked accounts searched.
    function searched(): string {
        const names = (vault?.accounts ?? []).filter(a => a.status === "unlocked").map(a => a.name);
        if (names.length === 0)
            return "your vault";
        if (names.length === 1)
            return names[0];
        return names.slice(0, -1).join(", ") + " and " + names[names.length - 1];
    }
}
