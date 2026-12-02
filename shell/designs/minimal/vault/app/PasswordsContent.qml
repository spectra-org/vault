pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../../../../modules/vault/keys.js" as K
import "../.."
import "../../blocks"
import "../accounts"
import "."

// The Passwords window's content (PA1 + PD1): the sidebar
// (folds with the header's button, Ctrl+B; hidden by itself in narrow
// windows), the header (title, search, Sync, Lock) over the list and the
// detail pane (the editor in its place while editing). The accounts page
// (106 kit, VA1) takes the list and the pane (the sidebar's Accounts row;
// also while there is no account at all). A short note at the foot
// (copied, saved); the keys on `?`. Esc closes the cheat sheet, the
// editor, the accounts page, the search, then the selection (never the
// window).
FocusScope {
    id: root

    property bool sidebarWanted: true
    property bool sheetOpen: false
    readonly property bool narrow: width < PasswordsLook.roomy
    property bool narrowSidebar: false
    readonly property bool sidebarShown: narrow ? narrowSidebar : sidebarWanted
    readonly property bool accounts: PasswordsApp.page === "accounts" || (Passwords.connected && Passwords.accounts.length === 0 && Passwords.fake === null)
    readonly property bool editing: Passwords.draft !== null

    function run(act: string, arg: var): void {
        switch (act) {
        case "select":
            Passwords.step(arg);
            list.scrollTo(Passwords.selected);
            break;
        case "search":
            header.focusSearch();
            break;
        case "new":
            Passwords.startNew("login");
            break;
        case "copy":
            if (Passwords.selected !== "")
                Passwords.copy(arg);
            break;
        case "reveal":
            if (Passwords.selected !== "")
                Passwords.reveal("password");
            break;
        case "edit":
            Passwords.startEdit();
            break;
        case "favorite":
            if (Passwords.detail)
                Passwords.setFavorite(!Passwords.detail.row.favorite);
            break;
        case "delete":
            if (Passwords.detail && (Passwords.detail.deleted ?? "") === "")
                Passwords.remove(false);
            break;
        case "sidebar":
            if (narrow)
                narrowSidebar = !narrowSidebar;
            else
                sidebarWanted = !sidebarWanted;
            break;
        case "sync":
            Passwords.sync();
            break;
        case "lock":
            Passwords.lockAll();
            break;
        case "help":
            sheetOpen = !sheetOpen;
            break;
        }
    }
    function closeTop(): bool {
        if (sheetOpen)
            sheetOpen = false;
        else if (editing)
            Passwords.cancelEdit();
        else if (accounts && PasswordsApp.page === "accounts")
            PasswordsApp.page = "";
        else if (Passwords.query !== "")
            Passwords.query = "";
        else if (Passwords.selected !== "")
            Passwords.select("");
        else
            return false;
        root.forceActiveFocus();
        return true;
    }

    Keys.onPressed: e => {
        const c = K.combo(e.key, e.text, e.modifiers);
        if (c === "escape") {
            e.accepted = closeTop();
            return;
        }
        if (c === "ctrl+enter" && editing) {
            Passwords.save();
            e.accepted = true;
            return;
        }
        const f = root.Window.activeFocusItem;
        const field = f !== null && f.cursorPosition !== undefined && f.readOnly !== true;
        if ((editing || accounts) && !c.startsWith("ctrl+"))
            return;
        const r = K.step(c, {
            field: field
        });
        if (r.act !== null) {
            run(r.act, r.arg);
            e.accepted = true;
        }
    }
    Connections {
        target: PasswordsApp
        function onSearchAskedChanged(): void {
            Qt.callLater(() => root.run("search", null));
        }
    }
    onEditingChanged: {
        if (!editing)
            Qt.callLater(() => root.forceActiveFocus());
    }

    Row {
        id: body
        x: Look.space.md
        y: Look.space.md
        width: parent.width - 2 * Look.space.md
        height: parent.height - 2 * Look.space.md
        spacing: Look.space.md

        PasswordsSidebar {
            id: sidebar
            visible: root.sidebarShown
            width: PasswordsLook.sidebar
            height: body.height
        }

        Item {
            id: main
            width: body.width - (sidebar.visible ? sidebar.width + body.spacing : 0)
            height: body.height

            PasswordsHeader {
                id: header
                width: parent.width
                sidebarShown: root.sidebarShown
                onSidebarToggled: root.run("sidebar", null)
                onDone: root.forceActiveFocus()
            }

            Item {
                id: area
                anchors.top: header.bottom
                anchors.topMargin: Look.space.md
                width: parent.width
                height: parent.height - header.height - Look.space.md

                Loader {
                    anchors.fill: parent
                    active: root.accounts
                    sourceComponent: Passwords.private_ ? sharingNote : accountsPage
                }
                Component {
                    id: accountsPage
                    Surface {
                        radius: Look.radiusInside(Look.radiusLarge)
                        level: "high"
                        bordered: false
                        VaultAccountsPage {
                            anchors.fill: parent
                            anchors.margins: Look.space.md
                        }
                    }
                }
                Component {
                    id: sharingNote
                    Item {
                        Label {
                            anchors.centerIn: parent
                            role: "title"
                            text: "Accounts hidden while sharing"
                        }
                    }
                }

                PasswordsList {
                    id: list
                    visible: !root.accounts
                    width: Math.min(PasswordsLook.list, area.width / 2)
                    height: area.height
                }
                Surface {
                    id: pane
                    visible: !root.accounts
                    anchors.left: list.right
                    anchors.leftMargin: Look.space.md
                    anchors.right: parent.right
                    height: area.height
                    radius: Look.radiusInside(Look.radiusLarge)
                    level: "high"
                    bordered: false

                    PasswordsDetail {
                        anchors.fill: parent
                        visible: !root.editing
                    }
                    Loader {
                        id: editor
                        anchors.fill: parent
                        active: root.editing
                        onLoaded: Qt.callLater(() => item?.focusForm())
                        sourceComponent: PasswordsEditor {}
                    }
                }
            }
        }
    }

    // The note at the foot (copied, saved, an error).
    Rectangle {
        visible: Passwords.note !== ""
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Look.space.xl
        width: noteLabel.implicitWidth + 2 * Look.space.xl
        height: Look.control.md
        radius: height / 2
        color: Theme.surfaceContainerHighest
        z: 3

        Label {
            id: noteLabel
            anchors.centerIn: parent
            role: "bodyStrong"
            text: Passwords.note
        }
    }

    // `?`: the keys.
    KeysOverlay {
        anchors.fill: parent
        visible: root.sheetOpen
        z: 4
        groups: K.sheet()
        onClosed: root.sheetOpen = false
    }
}
