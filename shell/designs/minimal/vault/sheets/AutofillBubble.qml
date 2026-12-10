pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../../../modules/vault/sheets.js" as S

// The autofill bubble: under the
// focused login field, its notch pointing at it. The logins for the window
// (at most five; the first with the key hint: the fill key as bound in
// Hyprland, or `[autofill] hint_key`), a quiet
// "Unlock <name>…" row per locked account, then "Other logins…" (opens
// in place: every match and a search over every login) and
// "Passwords" (the app). States: the code step (the item just filled: its
// code with the ring, Fill), locked (the account's PIN or master password
// inline; the bubble has the keyboard then), a passkey for the site (a
// hint: the page's own passkey button starts it). A click answers; with
// the keyboard (the fill key) ↑/↓, Enter, Esc. Once per app a quiet line
// "Only <account> in <app>?" (114, `suggest`) under it. A search pick not
// for this page asks first (`confirm`, AutofillConfirm). The inline unlock
// with the finger (FV2, decision 171): while the service's reader listens
// it is the small print ("Touch the reader to fill", "Use PIN" to type; a
// key with the keyboard switches too); the service opens the account on a
// match and the logins follow. No key held: one line says an unlock comes
// first.
//   sheet: the service's `autofill` sheet; busy: an answer is on its way
//   notchX: the notch's x (the field's left edge, in the bubble); up: the
//   bubble sits above the field (the notch at its foot)
//   answered(a): {ok, choice, secret, method}
FocusScope {
    id: root

    property var sheet: null
    property bool busy: false
    property real notchX: Look.space.xl
    property bool up: false
    property int current: 0
    property bool password: false

    signal answered(var a)

    readonly property var choices: sheet?.choices ?? []
    readonly property bool codeStep: sheet?.code !== undefined && sheet?.code !== null
    readonly property bool locked: (sheet?.locked ?? "") !== ""
    readonly property var finger: locked ? sheet?.finger ?? null : null
    // Typing chosen over the finger.
    property bool typing: false
    readonly property bool fingerFirst: S.fingerLive(finger) && (!typing || finger.state === "matched")
    onLockedChanged: typing = false
    // Locked accounts: one quiet "Unlock <name>…" row each.
    readonly property var unlocks: locked || codeStep ? [] : sheet?.unlock ?? []
    // "Other logins…" picked: every match, and a search over every login.
    readonly property bool expanded: sheet?.expanded ?? false
    property string query: ""
    // A pick not for this page: asked first (AutofillConfirm).
    readonly property var confirm: sheet?.confirm ?? null
    readonly property bool confirming: confirm !== null
    readonly property var rows: {
        if (locked || codeStep || confirming)
            return [];
        const q = query.trim().toLowerCase();
        if (!expanded || q === "")
            return choices;
        return (sheet?.all ?? []).filter(r => (r.name + " " + r.subtitle + " " + r.host).toLowerCase().includes(q));
    }
    readonly property var actions: confirming ? confirmBox.actions : codeStep ? ["code"] : rows.map((c, i) => "row" + i).concat(unlocks.map((u, i) => "unlock" + i)).concat(expanded ? ["app"] : ["other", "app"])

    onExpandedChanged: {
        query = "";
        current = 0;
        if (expanded)
            search.forceActiveFocus();
    }
    onConfirmingChanged: {
        current = 0;
        if (confirming)
            forceActiveFocus();
    }
    onQueryChanged: current = 0
    onCurrentChanged: list.positionViewAtIndex(current, ListView.Contain)

    function pick(i: int): void {
        if (busy)
            return;
        if (codeStep) {
            answered({
                ok: true,
                choice: sheet.code_id + "|code"
            });
            return;
        }
        const a = actions[i] ?? "";
        if (confirming) {
            answered(a === "cancel" ? {
                ok: false
            } : {
                ok: true,
                choice: a + ":" + confirm.id
            });
            return;
        }
        if (a === "other" || a === "app")
            answered({
                ok: true,
                choice: a
            });
        else if (a.startsWith("unlock"))
            answered({
                ok: true,
                choice: "ask_unlock:" + unlocks[Number(a.slice(6))].name
            });
        else if (a.startsWith("row"))
            answered({
                ok: true,
                choice: rows[Number(a.slice(3))].id + "|fill"
            });
    }
    // What shows as typed (the gallery; a real bubble is typed into).
    function fill(s: string): void {
        (password ? secretField.input : pins.input).text = s;
    }
    // From the finger to typing: the PIN (`pin`) or the master password.
    function typeInstead(pin: bool): void {
        password = !(pin && (sheet?.pin ?? false));
        typing = true;
        (password ? secretField : pins).forceActiveFocus();
    }
    function unlock(): void {
        const s = password ? secretField.take() : pins.take();
        if (s !== "")
            answered({
                ok: true,
                choice: "unlock:" + sheet.locked,
                secret: s,
                method: password ? "password" : "pin"
            });
    }

    implicitWidth: VaultLook.bubbleWidth
    implicitHeight: card.height + VaultLook.notch

    Keys.onPressed: e => {
        if (e.key === Qt.Key_Escape) {
            answered({
                ok: false
            });
        } else if (fingerFirst && e.text !== "" && e.text.trim() !== "") {
            // The key that switched goes in.
            typeInstead((sheet?.pin ?? false) && /^[0-9]$/.test(e.text));
            (password ? secretField.input : pins.input).text += e.text;
        } else if (locked) {
            return;
        } else if (e.key === Qt.Key_Down) {
            current = Math.min(actions.length - 1, current + 1);
        } else if (e.key === Qt.Key_Up) {
            current = Math.max(0, current - 1);
        } else if (e.key === Qt.Key_Return || e.key === Qt.Key_Enter) {
            pick(current);
        } else {
            return;
        }
        e.accepted = true;
    }

    // The notch: a small square turned 45°, under the card's edge.
    Rectangle {
        x: Math.max(Look.radiusNormal, Math.min(root.width - Look.radiusNormal - width, root.notchX - width / 2))
        y: root.up ? card.y + card.height - height / 2 - 1 : VaultLook.notch - height / 2 + 1
        width: VaultLook.notch * 2
        height: width
        rotation: 45
        color: card.color
        border.width: Look.stroke.hairline
        border.color: Look.surfaceColor("highest")
    }
    Surface {
        id: card
        y: root.up ? 0 : VaultLook.notch
        width: root.width
        height: col.implicitHeight + 2 * Look.space.sm
        radius: Look.radiusNormal
        level: "normal"
        floating: true

        Column {
            id: col
            x: Look.space.sm
            y: Look.space.sm
            width: parent.width - 2 * Look.space.sm
            spacing: 2

            // The header: what it is for.
            Row {
                x: Look.space.sm
                height: Look.control.sm
                spacing: Look.space.sm

                Icon {
                    anchors.verticalCenter: parent.verticalCenter
                    name: root.confirming ? "warning" : root.locked ? "lock" : root.codeStep ? "timer" : "passkey"
                    size: Look.icon.sm
                    color: Theme.primary
                }
                Label {
                    anchors.verticalCenter: parent.verticalCenter
                    width: col.width - 3 * Look.space.sm - Look.icon.sm
                    role: "label"
                    color: Theme.onSurfaceVariant
                    font.capitalization: Font.AllUppercase
                    font.letterSpacing: 0.5
                    elide: Text.ElideRight
                    text: root.confirming ? "Not a login for this site" : root.locked ? root.sheet.locked + " is locked" : root.codeStep ? "Code for " + (root.sheet?.code_item ?? "") : root.expanded ? (root.query.trim() !== "" ? root.rows.length + " found" : "Other logins") : root.choices.length === 0 && root.unlocks.length > 0 ? "Unlock to fill" : (root.choices.length > 1 ? root.choices.length + " logins for " : "") + ((root.sheet?.host ?? "") !== "" ? root.sheet.host : (root.sheet?.app ?? ""))
                }
            }

            AutofillConfirm {
                id: confirmBox
                visible: root.confirming
                width: col.width
                confirm: root.confirm
                current: root.current
                onPicked: i => root.pick(i)
            }

            // Locked: the PIN (or the master password) inline.
            Column {
                visible: root.locked
                width: col.width
                spacing: Look.space.sm

                FingerCheck {
                    visible: root.fingerFirst
                    x: Look.space.sm
                    width: col.width - 2 * Look.space.sm
                    finger: root.finger
                    verb: "fill"
                    link: root.sheet?.pin ?? false ? "Use PIN" : "Use master password"
                    onTypeChosen: root.typeInstead(true)
                }
                Label {
                    visible: !root.fingerFirst
                    x: Look.space.sm
                    role: "bodySmall"
                    color: Theme.onSurfaceVariant
                    text: root.password || !(root.sheet?.pin ?? false) ? "Enter the master password to fill" : "Enter your PIN to fill"
                }
                PinBoxes {
                    id: pins
                    visible: !root.fingerFirst && !root.password && (root.sheet?.pin ?? false)
                    x: Look.space.sm
                    focus: visible && root.locked
                    error: (root.sheet?.error ?? "") !== ""
                    onAccepted: root.unlock()
                }
                SecretField {
                    id: secretField
                    visible: !root.fingerFirst && (root.password || !(root.sheet?.pin ?? false))
                    width: col.width
                    placeholder: "Master password"
                    focus: visible && root.locked
                    error: (root.sheet?.error ?? "") !== ""
                    onAccepted: root.unlock()
                }
                Label {
                    visible: (root.sheet?.error ?? "") !== ""
                    x: Look.space.sm
                    width: col.width - 2 * Look.space.sm
                    role: "bodySmall"
                    color: Theme.error
                    wrapMode: Text.Wrap
                    text: root.sheet?.error ?? ""
                }
                Label {
                    visible: text !== ""
                    x: Look.space.sm
                    width: col.width - 2 * Look.space.sm
                    role: "bodySmall"
                    color: Theme.onSurfaceVariant
                    wrapMode: Text.Wrap
                    text: root.fingerFirst ? "" : S.fingerShort(root.finger, !root.password && (root.sheet?.pin ?? false))
                }
                ListRow {
                    visible: !root.fingerFirst && (root.sheet?.pin ?? false)
                    width: col.width
                    implicitHeight: Look.control.md
                    radius: Look.radiusSmall
                    Accessible.name: root.password ? "Use the PIN" : "Use master password"
                    onClicked: root.password = !root.password

                    Label {
                        x: Look.space.md
                        anchors.verticalCenter: parent.verticalCenter
                        role: "bodyStrong"
                        color: Theme.primary
                        text: root.password ? "Use the PIN" : "Use master password"
                    }
                }
            }

            // The code step.
            ListRow {
                visible: root.codeStep
                width: col.width
                implicitHeight: VaultLook.row
                radius: Look.radiusSmall
                selected: true
                Accessible.name: "Fill the code"
                onClicked: root.pick(0)

                Item {
                    id: ringBox
                    x: Look.space.md
                    anchors.verticalCenter: parent.verticalCenter
                    width: VaultLook.bubbleRing
                    height: width

                    Ring {
                        anchors.fill: parent
                        size: VaultLook.bubbleRing
                        thickness: Look.stroke.ringGap
                        value: (root.sheet?.code?.left ?? 0) / Math.max(1, root.sheet?.code?.period ?? 30)
                    }
                    Label {
                        anchors.centerIn: parent
                        role: "caption"
                        tabular: true
                        color: Theme.onSurfaceVariant
                        text: root.sheet?.code?.left ?? ""
                    }
                }
                Column {
                    anchors.left: ringBox.right
                    anchors.leftMargin: Look.space.md
                    anchors.verticalCenter: parent.verticalCenter

                    Label {
                        role: "headline"
                        tabular: true
                        color: Theme.primary
                        text: {
                            const c = root.sheet?.code?.code ?? "";
                            return c.length === 6 ? c.slice(0, 3) + " " + c.slice(3) : c;
                        }
                    }
                    Label {
                        role: "bodySmall"
                        color: Theme.onSurfaceVariant
                        text: "new code in " + (root.sheet?.code?.left ?? 0) + " s"
                    }
                }
                Kbd {
                    anchors.right: parent.right
                    anchors.rightMargin: Look.space.md
                    anchors.verticalCenter: parent.verticalCenter
                    text: "Fill"
                }
            }

            // A passkey for this site: the page starts it.
            Item {
                visible: !root.confirming && !root.locked && !root.codeStep && (root.sheet?.passkey ?? "") !== ""
                width: col.width
                height: VaultLook.row

                Rectangle {
                    id: pkTile
                    x: Look.space.md
                    anchors.verticalCenter: parent.verticalCenter
                    width: VaultLook.rowIcon
                    height: width
                    radius: Look.radiusSmall
                    color: Theme.primaryContainer

                    Icon {
                        anchors.centerIn: parent
                        name: "passkey"
                        size: Look.icon.md
                        color: Theme.onPrimaryContainer
                    }
                }
                Column {
                    anchors.left: pkTile.right
                    anchors.leftMargin: Look.space.md
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter

                    Label {
                        width: parent.width
                        role: "bodyStrong"
                        elide: Text.ElideRight
                        text: "Passkey · " + (root.sheet?.passkey ?? "")
                    }
                    Label {
                        width: parent.width
                        role: "bodySmall"
                        color: Theme.onSurfaceVariant
                        elide: Text.ElideRight
                        text: "Use the page's passkey button"
                    }
                }
            }

            // The logins (expanded: every match, or the search's hits).
            StyledListView {
                id: list
                readonly property int shown: Math.min(count, VaultLook.maxRows)
                visible: count > 0
                width: col.width
                height: shown * VaultLook.row + Math.max(0, shown - 1) * spacing
                spacing: 2
                clip: true
                interactive: count > VaultLook.maxRows
                boundsBehavior: Flickable.StopAtBounds
                model: root.rows

                delegate: AutofillRow {
                    width: list.width
                    selected: root.current === index
                    hint: index === 0 && !root.expanded ? (root.sheet?.keyboard ? "↵" : (root.sheet?.hint ?? "")) : ""
                    onClicked: root.pick(index)
                }
            }

            // Locked accounts: their logins can't be matched until then.
            Repeater {
                model: root.unlocks

                ListRow {
                    id: unlockRow
                    required property var modelData
                    required property int index
                    width: col.width
                    implicitHeight: Look.control.md
                    radius: Look.radiusSmall
                    selected: root.current === root.rows.length + index
                    Accessible.name: "Unlock " + modelData.name
                    onClicked: root.pick(root.rows.length + index)

                    Icon {
                        id: lockIcon
                        x: Look.space.md
                        anchors.verticalCenter: parent.verticalCenter
                        name: "lock"
                        size: Look.icon.md
                        color: unlockRow.fgVariant
                    }
                    Label {
                        anchors.left: lockIcon.right
                        anchors.leftMargin: Look.space.md
                        anchors.right: parent.right
                        anchors.rightMargin: Look.space.md
                        anchors.verticalCenter: parent.verticalCenter
                        role: "body"
                        color: unlockRow.fgVariant
                        elide: Text.ElideRight
                        text: "Unlock " + unlockRow.modelData.name + "…"
                    }
                }
            }

            Rectangle {
                visible: !root.confirming && !root.locked && !root.codeStep
                x: Look.space.sm
                width: col.width - 2 * Look.space.sm
                height: Look.stroke.hairline
                color: Look.surfaceColor("highest")
            }
            // Expanded: search every login of the open accounts.
            Field {
                id: search
                visible: root.expanded
                width: col.width
                icon: "search"
                placeholder: "Search all logins…"
                focus: root.expanded
                onTextChanged: root.query = text
                onAccepted: root.pick(root.current)
                // ↑/↓ move in the list while typing.
                onKeyPressed: e => {
                    if (e.key === Qt.Key_Down)
                        root.current = Math.min(root.actions.length - 1, root.current + 1);
                    else if (e.key === Qt.Key_Up)
                        root.current = Math.max(0, root.current - 1);
                    else
                        return;
                    e.accepted = true;
                }
            }
            Repeater {
                model: root.confirming || root.locked || root.codeStep ? [] : root.expanded ? [["open_in_new", "Passwords", "app"]] : [["key", (root.sheet?.more ?? 0) > 0 ? "Other logins… (" + root.sheet.more + " more)" : "Other logins…", "other"], ["open_in_new", "Passwords", "app"]]

                ListRow {
                    id: link
                    required property var modelData
                    required property int index
                    readonly property int action: root.rows.length + root.unlocks.length + index
                    width: col.width
                    implicitHeight: Look.control.md
                    radius: Look.radiusSmall
                    selected: root.current === action
                    Accessible.name: modelData[1]
                    onClicked: root.pick(action)

                    Icon {
                        id: linkIcon
                        x: Look.space.md
                        anchors.verticalCenter: parent.verticalCenter
                        name: link.modelData[0]
                        size: Look.icon.md
                        color: link.fgVariant
                    }
                    Label {
                        anchors.left: linkIcon.right
                        anchors.leftMargin: Look.space.md
                        anchors.verticalCenter: parent.verticalCenter
                        role: "bodyStrong"
                        color: link.fg
                        text: link.modelData[1]
                    }
                }
            }
            AutofillSuggest {
                visible: (root.sheet?.suggest ?? "") !== "" && !root.locked && !root.codeStep && !root.expanded
                width: col.width
                account: root.sheet?.suggest ?? ""
                app: root.sheet?.app ?? ""
                onAnswered: choice => root.answered({
                        ok: true,
                        choice: choice
                    })
            }
        }
    }
}
