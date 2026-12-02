pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../../../../modules/vault/passwords.js" as P
import "../.."
import "../../blocks"
import "."

// The item in edit (PD1: in place, the detail's pane turns
// into fields; Cancel / Done in its header, Ctrl+Enter saves, Esc
// cancels). A login: name, user name, password (the eye shows it; the dice
// open the generator), the authenticator key, the websites and apps it
// fills on (each with its match rule; a click on the rule steps through
// them), notes. A note: name and notes. Account (new items) and folder as
// chips that open a short list. Other kinds keep their own fields (name,
// folder, notes change here).
Item {
    id: root

    readonly property var d: Passwords.draft
    readonly property bool isNew: (d?.id ?? "") === ""
    readonly property bool login: d?.kind === "login"
    property bool reveal: false
    property bool generatorOpen: false
    // "" | "account" | "folder": the open chip list.
    property string picking: ""

    readonly property var folders: Passwords.groups.filter(g => g.kind === "folder" && g.account === (d?.account ?? ""))
    readonly property var unlocked: Passwords.accounts.filter(a => a.status === "unlocked")

    function focusForm(): void {
        nameField.forceActiveFocus();
    }
    function setLink(i: int, key: string, value: var): void {
        const links = (d?.links ?? []).map(l => Object.assign({}, l));
        links[i][key] = value;
        Passwords.setDraft("links", links);
    }

    StyledFlickable {
        id: flick
        anchors.fill: parent
        contentHeight: form.implicitHeight + 2 * Look.space.xl
        boundsBehavior: Flickable.StopAtBounds
        clip: true

        Column {
            id: form
            x: Look.space.xl
            y: Look.space.xl
            width: Math.min(flick.width - 2 * Look.space.xl, PasswordsLook.detailMax)
            spacing: Look.space.lg

            Item {
                width: parent.width
                height: PasswordsLook.heroAvatar

                ItemAvatar {
                    id: avatar
                    size: PasswordsLook.heroAvatar
                    name: root.d?.name ?? ""
                    kind: root.d?.kind ?? "login"
                }
                Field {
                    id: nameField
                    anchors.left: avatar.right
                    anchors.leftMargin: Look.space.lg
                    anchors.right: buttons.left
                    anchors.rightMargin: Look.space.md
                    anchors.verticalCenter: parent.verticalCenter
                    placeholder: root.login ? "Name (the site or app)" : "Name"
                    fill: Look.surfaceColor("normal")
                    Component.onCompleted: text = root.d?.name ?? ""
                    Binding {
                        target: nameField
                        property: "text"
                        value: root.d?.name ?? ""
                        when: !nameField.focused
                        restoreMode: Binding.RestoreNone
                    }
                    Connections {
                        target: nameField.input
                        function onTextEdited(): void {
                            Passwords.setDraft("name", nameField.text);
                        }
                    }
                }
                Row {
                    id: buttons
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Look.space.sm

                    Button {
                        kind: "tonal"
                        text: "Cancel"
                        onClicked: Passwords.cancelEdit()
                    }
                    Button {
                        text: Passwords.saving ? "Saving…" : "Done"
                        enabled: !Passwords.saving
                        onClicked: Passwords.save()
                    }
                }
            }

            // Account (new items only) and folder.
            Flow {
                width: parent.width
                spacing: Look.space.sm

                Chip {
                    id: accountChip
                    kind: "surface"
                    icon: "person"
                    text: (root.d?.account ?? "") + (root.isNew && root.unlocked.length > 1 ? "  ▾" : "")
                    MouseArea {
                        anchors.fill: parent
                        enabled: root.isNew && root.unlocked.length > 1
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.picking = root.picking === "account" ? "" : "account"
                    }
                }
                Chip {
                    id: folderChip
                    kind: "surface"
                    icon: "folder"
                    text: (root.folders.find(f => f.id === root.d?.folder)?.name ?? "No folder") + "  ▾"
                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.picking = root.picking === "folder" ? "" : "folder"
                    }
                }
            }
            // The open chip's list.
            Flow {
                visible: root.picking !== ""
                width: parent.width
                spacing: Look.space.sm

                Repeater {
                    model: root.picking === "account" ? root.unlocked.map(a => ({
                                id: a.name,
                                name: a.name
                            })) : [
                        {
                            id: "",
                            name: "No folder"
                        }
                    ].concat(root.folders)

                    Chip {
                        id: pick
                        required property var modelData
                        kind: (root.picking === "account" ? root.d?.account : root.d?.folder) === modelData.id ? "accent" : "outline"
                        text: modelData.name
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                if (root.picking === "account") {
                                    Passwords.setDraft("account", pick.modelData.id);
                                    Passwords.setDraft("folder", "");
                                } else {
                                    Passwords.setDraft("folder", pick.modelData.id);
                                }
                                root.picking = "";
                            }
                        }
                    }
                }
            }

            EditField {
                visible: root.login
                width: parent.width
                key: "username"
                label: "User name"
                placeholder: "Email or user name"
            }
            EditField {
                id: passwordField
                visible: root.login
                width: parent.width
                key: "password"
                label: "Password"
                placeholder: "Password"
                password: true
                reveal: root.reveal

                IconButton {
                    size: "md"
                    kind: "plain"
                    icon: root.reveal ? "visibility_off" : "visibility"
                    accessibleName: root.reveal ? "Hide" : "Show"
                    onClicked: root.reveal = !root.reveal
                }
                IconButton {
                    size: "md"
                    kind: "tonal"
                    icon: "casino"
                    accessibleName: "Generate a password"
                    onClicked: root.generatorOpen = !root.generatorOpen
                }
            }
            EditField {
                visible: root.login
                width: parent.width
                key: "totp"
                label: "Verification code"
                placeholder: "Authenticator key or otpauth:// link"
                password: true
                reveal: true
            }

            // Websites and apps.
            Column {
                visible: root.login
                width: parent.width
                spacing: Look.space.xs

                Label {
                    x: Look.space.lg
                    role: "label"
                    color: Theme.onSurfaceVariant
                    text: "Fills on"
                }
                Repeater {
                    model: root.d?.links ?? []

                    Item {
                        id: linkRow
                        required property var modelData
                        required property int index
                        width: form.width
                        height: Look.control.lg

                        Field {
                            id: linkField
                            anchors.left: parent.left
                            anchors.right: rule.left
                            anchors.rightMargin: Look.space.sm
                            icon: linkRow.modelData.uri.startsWith("app://") ? "apps" : "language"
                            placeholder: "https://example.org or app://<window class>"
                            fill: Look.surfaceColor("normal")
                            Component.onCompleted: text = linkRow.modelData.uri
                            Binding {
                                target: linkField
                                property: "text"
                                value: linkRow.modelData.uri
                                when: !linkField.focused
                                restoreMode: Binding.RestoreNone
                            }
                            Connections {
                                target: linkField.input
                                function onTextEdited(): void {
                                    root.setLink(linkRow.index, "uri", linkField.text);
                                }
                            }
                        }
                        Button {
                            id: rule
                            anchors.right: remove.left
                            anchors.rightMargin: Look.space.xs
                            anchors.verticalCenter: parent.verticalCenter
                            size: "sm"
                            kind: "tonal"
                            text: P.ruleText(linkRow.modelData.match)
                            onClicked: root.setLink(linkRow.index, "match", ((linkRow.modelData.match ?? 0) + 1) % 6)
                        }
                        IconButton {
                            id: remove
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            size: "sm"
                            kind: "plain"
                            icon: "close"
                            accessibleName: "Remove"
                            onClicked: Passwords.setDraft("links", (root.d?.links ?? []).filter((l, i) => i !== linkRow.index))
                        }
                    }
                }
                Row {
                    spacing: Look.space.sm

                    Button {
                        size: "sm"
                        kind: "tonal"
                        icon: "add"
                        text: "Website"
                        onClicked: Passwords.setDraft("links", (root.d?.links ?? []).concat([
                            {
                                uri: "https://",
                                match: null
                            }
                        ]))
                    }
                    Button {
                        size: "sm"
                        kind: "tonal"
                        icon: "apps"
                        text: "App"
                        onClicked: Passwords.setDraft("links", (root.d?.links ?? []).concat([
                            {
                                uri: "app://",
                                match: null
                            }
                        ]))
                    }
                }
            }

            // Notes.
            Column {
                width: parent.width
                spacing: Look.space.xs

                Label {
                    x: Look.space.lg
                    role: "label"
                    color: Theme.onSurfaceVariant
                    text: "Notes"
                }
                Rectangle {
                    width: parent.width
                    height: Math.max(Look.control.lg * 2, notes.contentHeight + 2 * Look.space.md)
                    radius: Look.radiusNormal
                    color: Look.surfaceColor("normal")
                    border.width: notes.activeFocus ? Look.stroke.ring : 0
                    border.color: Theme.primary

                    TextEdit {
                        id: notes
                        x: Look.space.lg
                        y: Look.space.md
                        width: parent.width - 2 * Look.space.lg
                        wrapMode: TextEdit.Wrap
                        color: Theme.onSurface
                        selectionColor: Theme.primary
                        font.family: Look.fontFamily
                        font.pixelSize: Look.type.input.size
                        Binding {
                            target: notes
                            property: "text"
                            value: root.d?.notes ?? ""
                            when: !notes.activeFocus
                            restoreMode: Binding.RestoreNone
                        }
                        onTextChanged: {
                            if (activeFocus)
                                Passwords.setDraft("notes", text);
                        }
                    }
                }
            }

            Label {
                visible: Passwords.error !== ""
                width: parent.width
                role: "body"
                color: Theme.error
                wrapMode: Text.Wrap
                text: Passwords.error
            }
        }
    }

    // The generator, under the password field.
    MouseArea {
        anchors.fill: parent
        visible: root.generatorOpen
        onClicked: root.generatorOpen = false
    }
    Loader {
        active: root.generatorOpen
        x: Math.max(Look.space.md, form.x + form.width - PasswordsLook.generator)
        y: passwordField.y + passwordField.height + form.y - flick.contentY + Look.space.xs
        sourceComponent: GeneratorPopover {
            onClosed: root.generatorOpen = false
        }
    }
}
