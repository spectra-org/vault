import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../.."
import "../../blocks"
import "."

// The Passwords header (PA1): the sidebar button, the
// filter's title and what it holds, the search (/ or Ctrl+F; Esc clears
// it, then leaves), Sync now and Lock all.
//   sidebarShown: the sidebar is there (the button is quiet then)
//   sidebarToggled(), done() (the search gave the keyboard back)
Item {
    id: root

    property bool sidebarShown: true
    signal sidebarToggled
    signal done

    function focusSearch(): void {
        search.forceActiveFocus();
    }

    implicitHeight: Look.control.lg

    // The empty space moves the window when the desktop draws no title
    // bar (179 WC1); on Hyprland it does nothing.
    WindowDragArea {
        anchors.fill: parent
    }

    IconButton {
        id: menu
        anchors.verticalCenter: parent.verticalCenter
        icon: "side_navigation"
        kind: "plain"
        accessibleName: "Sidebar"
        onClicked: root.sidebarToggled()
    }
    Row {
        anchors.left: menu.right
        anchors.leftMargin: Look.space.md
        anchors.right: search.left
        anchors.rightMargin: Look.space.md
        anchors.verticalCenter: parent.verticalCenter
        spacing: Look.space.md
        clip: true

        Label {
            anchors.verticalCenter: parent.verticalCenter
            role: "headline"
            text: Passwords.title
        }
        Label {
            anchors.verticalCenter: parent.verticalCenter
            role: "body"
            color: Theme.onSurfaceVariant
            text: Passwords.private_ ? "Hidden while sharing" : Passwords.list.length + (Passwords.list.length === 1 ? " item" : " items")
        }
    }
    Field {
        id: search
        anchors.right: actions.left
        anchors.rightMargin: Look.space.sm
        anchors.verticalCenter: parent.verticalCenter
        width: PasswordsLook.search
        height: Look.control.md
        icon: "search"
        placeholder: "Search passwords"
        hint: text === "" && !focused ? "/" : ""
        text: Passwords.query
        onTextChanged: Passwords.query = text
        onKeyPressed: e => {
            if (e.key === Qt.Key_Escape) {
                if (text !== "")
                    text = "";
                else
                    root.done();
                e.accepted = true;
            } else if (e.key === Qt.Key_Down || e.key === Qt.Key_Return || e.key === Qt.Key_Enter) {
                if (Passwords.selected === "" && Passwords.list.length > 0)
                    Passwords.select(Passwords.list[0].id);
                root.done();
                e.accepted = true;
            }
        }
    }
    Row {
        id: actions
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        spacing: Look.space.xs

        IconButton {
            icon: "sync"
            kind: "plain"
            accessibleName: "Sync now"
            onClicked: Passwords.sync()
        }
        IconButton {
            icon: "lock"
            kind: "tonal"
            accessibleName: "Lock every account"
            onClicked: Passwords.lockAll()
        }
        WindowControls {
            anchors.verticalCenter: parent.verticalCenter
        }
    }
}
