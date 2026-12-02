pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../../../modules/vault/sheets.js" as S

// PN1, save a new passkey: where it
// goes, one section per account: its logins for the site ("replaces the
// passkey" when one already holds one) and a New login; the login with the
// passkey's user name selected. With `verify` the chosen account's PIN or
// master password inline. ↑/↓ choose, Enter saves, Esc cancels.
//   sheet: {id, kind: "passkey_save", rp, user, targets: [{id, account,
//          name, username, has_passkey}], accounts, verify, error}
//   vault, busy; answered(a): {ok, choice, secret?, method?} or {ok: false}
FocusScope {
    id: root

    property var sheet: null
    property var vault: null
    property bool busy: false
    readonly property var sections: S.saveSections(sheet)
    // Every row in order, for ↑/↓.
    readonly property var order: sections.reduce((all, s) => all.concat(s.rows.map(r => r.id)), [])
    property string choice: S.saveDefault(sheet)

    signal answered(var a)

    width: card.width
    height: card.height

    function save(): void {
        if (busy || choice === "")
            return;
        const a = {
            ok: true,
            choice: choice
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
        if (order.length === 0)
            return;
        const i = order.indexOf(choice);
        choice = order[(Math.max(0, i) + d + order.length) % order.length];
    }
    onSheetChanged: {
        if (!order.includes(choice))
            choice = S.saveDefault(sheet);
        if ((sheet?.error ?? "") !== "")
            card.shake();
        focusInput();
    }
    function focusInput(): void {
        if (sheet?.verify === true)
            verify.forceActiveFocus();
        else
            root.forceActiveFocus();
    }
    Component.onCompleted: focusInput()

    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape) {
            root.cancel();
        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            root.save();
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

        SheetHeader {
            icon: "passkey"
            title: "Save a passkey for " + (root.sheet?.rp ?? "") + "?"
            subtitle: (root.sheet?.user ?? "") !== "" ? "for " + root.sheet.user : ""
        }
        SheetList {
            id: list
            width: parent.width

            Repeater {
                model: root.sections

                Column {
                    id: section
                    required property var modelData
                    width: list.width
                    spacing: Look.space.xs

                    Label {
                        leftPadding: Look.space.md
                        topPadding: Look.space.xs
                        role: "label"
                        color: Theme.onSurfaceVariant
                        font.capitalization: Font.AllUppercase
                        font.letterSpacing: 0.3
                        text: section.modelData.account
                    }
                    Repeater {
                        model: section.modelData.rows

                        SheetRow {
                            required property var modelData
                            width: list.width
                            radio: true
                            icon: modelData.icon
                            selected: root.choice === modelData.id
                            name: modelData.name
                            description: modelData.description
                            onClicked: root.choice = modelData.id
                        }
                    }
                }
            }
        }
        SheetVerify {
            id: verify
            visible: root.sheet?.verify === true
            width: parent.width
            account: S.choiceAccount(root.choice)
            pin: S.accountOf(root.vault, account)?.pin === true
            error: (root.sheet?.error ?? "") !== ""
            onAccepted: root.save()
        }
        SheetError {
            width: parent.width
            text: root.sheet?.error ?? ""
        }
        Row {
            anchors.right: parent.right
            spacing: Look.space.sm

            SheetButton {
                text: "Cancel"
                onClicked: root.cancel()
            }
            SheetButton {
                kind: "filled"
                enabled: !root.busy && root.choice !== ""
                text: root.busy ? "Saving…" : "Save"
                onClicked: root.save()
            }
        }
    }
}
