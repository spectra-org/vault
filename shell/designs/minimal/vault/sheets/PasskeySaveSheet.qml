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
// With the finger (FV2, decision 171), as on PK1: while the service's
// reader listens the check is the print ("Touch the reader to save", "Use
// PIN" to type); once the service shows a match the sheet saves on the
// chosen row with `method` "fingerprint" (the service checks its own match).
//   sheet: {id, kind: "passkey_save", rp, user, targets: [{id, account,
//          name, username, has_passkey}], accounts, verify, error,
//          finger?: {state, tries_left, hint}}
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
    readonly property var finger: sheet?.finger ?? null
    // Typing chosen over the finger ("Use PIN").
    property bool typing: false
    readonly property bool fingerFirst: sheet?.verify === true && S.fingerLive(finger) && !fingerFailed && (!typing || finger.state === "matched")
    property bool fingerSent: false
    // The service refused the finger for the chosen row's account: typing.
    property bool fingerFailed: false

    signal answered(var a)

    width: card.width
    height: card.height

    function save(): void {
        if (busy || choice === "" || (fingerFirst && finger?.state !== "matched"))
            return;
        const a = {
            ok: true,
            choice: choice
        };
        if (fingerFirst) {
            a.method = "fingerprint";
        } else if (sheet?.verify === true) {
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
        if ((sheet?.error ?? "") !== "") {
            card.shake();
            if (fingerSent) {
                fingerFailed = true;
                typing = true;
            }
        }
        focusInput();
        // The service saw a match: save on the chosen row.
        if (fingerFirst && finger?.state === "matched" && !fingerSent) {
            fingerSent = true;
            save();
        }
    }
    function focusInput(): void {
        if (sheet?.verify === true && !fingerFirst)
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
        FingerCheck {
            visible: root.fingerFirst
            width: parent.width
            finger: root.finger
            verb: "save"
            link: verify.pin ? "Use PIN" : "Use master password"
            onTypeChosen: {
                root.typing = true;
                root.focusInput();
            }
        }
        SheetInfo {
            width: parent.width
            text: root.sheet?.verify === true && !root.fingerFirst ? S.fingerLine(root.finger, verify.usePin) : ""
        }
        SheetVerify {
            id: verify
            visible: root.sheet?.verify === true && !root.fingerFirst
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
                visible: !root.fingerFirst
                kind: "filled"
                enabled: !root.busy && root.choice !== ""
                text: root.busy ? "Saving…" : "Save"
                onClicked: root.save()
            }
        }
    }
}
