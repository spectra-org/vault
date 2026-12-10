pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../../../modules/vault/sheets.js" as S

// WL1, which login to fill: a search
// that has the keyboard from the start (typing filters by name, user and
// host), the logins as rows (user · host, the account's chip) in a list
// that scrolls inside the card, then the actions as buttons with their
// keys and a hint line. Keys: Enter types (with [vault.type] enable; else
// copies the password), Shift+Enter copies the password, Ctrl+Enter the
// code, Ctrl+U the user name; ↑/↓ choose, Esc clears the search, then
// cancels. A `fill_request` (VS1, `request`): an app asked; it opens
// searched for its server (`query`), types even with typing off, and says
// where it types.
//   sheet: {id, kind: "which_login", app, host, password_field, choices:
//          [ItemRow], query, request}
//   vault (colours, `typing`), busy
//   answered(a): {ok, choice: "<row id>|type|password|username|totp"} or
//          {ok: false}
FocusScope {
    id: root

    property var sheet: null
    property var vault: null
    property bool busy: false
    readonly property var choices: sheet?.choices ?? []
    readonly property string query: search.text.trim().toLowerCase()
    readonly property var shown: query === "" ? choices : choices.filter(r => [r.name, r.subtitle, r.host].some(s => String(s ?? "").toLowerCase().includes(query)))
    readonly property bool request: sheet?.request === true
    readonly property bool typing: vault?.typing === true || request
    property int current: 0
    readonly property var chosen: shown[Math.max(0, Math.min(current, shown.length - 1))] ?? null

    signal answered(var a)

    width: card.width
    height: card.height

    onQueryChanged: current = 0

    function act(what: string): void {
        if (busy || !chosen || what === "")
            return;
        root.answered({
            ok: true,
            choice: chosen.id + "|" + what
        });
    }
    function cancel(): void {
        root.answered({
            ok: false
        });
    }
    function move(d: int): void {
        if (shown.length > 0)
            current = (current + d + shown.length) % shown.length;
    }
    // "firefox" → "Firefox".
    function appName(c: string): string {
        const s = String(c ?? "").split(".").pop();
        return s === "" ? "the app" : s[0].toUpperCase() + s.slice(1);
    }
    function key(event: var): void {
        const mods = {
            ctrl: (event.modifiers & Qt.ControlModifier) !== 0,
            shift: (event.modifiers & Qt.ShiftModifier) !== 0
        };
        const ret = event.key === Qt.Key_Return || event.key === Qt.Key_Enter;
        if (event.key === Qt.Key_Escape) {
            if (search.text !== "")
                search.text = "";
            else
                root.cancel();
        } else if (event.key === Qt.Key_Up) {
            root.move(-1);
        } else if (event.key === Qt.Key_Down) {
            root.move(1);
        } else if (ret || (event.key === Qt.Key_U && mods.ctrl)) {
            root.act(S.loginKey(ret ? "return" : "u", mods, root.chosen, root.typing));
        } else {
            return;
        }
        event.accepted = true;
    }
    Component.onCompleted: {
        search.text = sheet?.query ?? "";
        search.forceActiveFocus();
    }

    SheetCard {
        id: card
        wide: true

        SheetHeader {
            icon: "password"
            title: root.request ? "Fill for " + (root.sheet?.app ?? "") : "Fill a login in " + root.appName(root.sheet?.app)
            subtitle: root.sheet?.host ?? ""
        }
        Field {
            id: search
            width: parent.width
            icon: "search"
            placeholder: "Search logins"
            hint: root.query === "" ? "" : root.shown.length + " of " + root.choices.length
            onKeyPressed: event => root.key(event)
        }
        StyledListView {
            id: list
            width: parent.width
            height: Math.min(contentHeight, VaultLook.maxRows * (VaultLook.row + Look.space.xs))
            clip: true
            spacing: Look.space.xs
            interactive: contentHeight > height
            boundsBehavior: Flickable.StopAtBounds
            model: root.shown
            currentIndex: root.current
            highlightFollowsCurrentItem: false
            onCurrentIndexChanged: positionViewAtIndex(currentIndex, ListView.Contain)
            onCountChanged: Qt.callLater(() => list.positionViewAtIndex(list.currentIndex, ListView.Contain))

            delegate: SheetRow {
                id: lrow
                required property var modelData
                required property int index
                width: list.width
                icon: "key"
                selected: index === root.current
                name: modelData.name
                description: [modelData.subtitle, modelData.host].filter(s => s).join(" · ")
                onClicked: root.current = index

                AccountTag {
                    anchors.verticalCenter: parent.verticalCenter
                    name: lrow.modelData.account
                    tone: S.tone(root.vault, lrow.modelData.account)
                }
            }
        }
        Label {
            visible: root.shown.length === 0
            role: "body"
            color: Theme.onSurfaceVariant
            text: "No login matches “" + search.text.trim() + "”"
        }
        SheetInfo {
            width: parent.width
            text: root.request ? "Types the user, Tab, the password into the " + (root.sheet?.app ?? "") + " window. Nothing is sent to " + (root.sheet?.app ?? "") + " over a socket." : ""
        }
        Row {
            anchors.right: parent.right
            spacing: Look.space.sm

            SheetButton {
                visible: root.request && search.text !== ""
                text: "Search all"
                onClicked: search.text = ""
            }
            SheetButton {
                visible: !root.request && root.chosen?.has_totp === true
                text: "Copy code"
                keys: "Ctrl ↵"
                onClicked: root.act("totp")
            }
            SheetButton {
                visible: !root.request && root.chosen?.has_password === true
                kind: root.typing ? "tonal" : "filled"
                text: "Copy password"
                keys: root.typing ? "⇧ ↵" : "↵"
                onClicked: root.act("password")
            }
            SheetButton {
                visible: root.typing
                kind: "filled"
                icon: "keyboard"
                text: root.request ? "Fill" : "Type"
                keys: "↵"
                onClicked: root.act("type")
            }
        }
        Row {
            spacing: Look.space.lg

            Repeater {
                model: [["↑ ↓", "choose"], ["Ctrl U", "copy username"], ["Esc", "cancel"]]

                Row {
                    id: hint
                    required property var modelData
                    spacing: Look.space.sm

                    Kbd {
                        anchors.verticalCenter: parent.verticalCenter
                        text: hint.modelData[0]
                    }
                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        role: "bodySmall"
                        color: Theme.outline
                        text: hint.modelData[1]
                    }
                }
            }
        }
    }
}
