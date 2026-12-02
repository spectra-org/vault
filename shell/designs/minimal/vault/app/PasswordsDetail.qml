pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../../../../modules/vault/passwords.js" as P
import "../.."
import "../../blocks"
import "."

// The selected item (PD1 view): the hero (avatar, name,
// host; favourite, Edit, delete), chips (account, folder, collections, a
// security warning), the sign-in rows (user name, password: dots or shown
// for 20 s, the live code with its ring, passkeys), the card's or SSH
// key's rows, "Fills on" (websites and apps with their match rule), the
// notes (Show), the password history (opens the earlier ones), dates. In
// Deleted: Restore and Delete for good instead of Edit. While sharing:
// names only (the service sends no more).
Item {
    id: root

    readonly property var d: Passwords.detail
    readonly property var row: d?.row ?? null
    readonly property bool deleted: (d?.deleted ?? "") !== ""
    readonly property bool login: row?.kind === "login"

    function act(a: string): void {
        if (a.startsWith("copy:"))
            Passwords.copy(a.slice(5));
        else if (a.startsWith("show:"))
            Passwords.reveal(a.slice(5));
    }
    function dots(n: int): string {
        return "•".repeat(n);
    }

    StyledFlickable {
        id: flick
        anchors.fill: parent
        contentHeight: body.implicitHeight + 2 * Look.space.xl
        boundsBehavior: Flickable.StopAtBounds
        clip: true

        Column {
            id: body
            visible: root.d !== null
            x: Look.space.xl
            y: Look.space.xl
            width: Math.min(flick.width - 2 * Look.space.xl, PasswordsLook.detailMax)
            spacing: Look.space.lg

            // --- The hero ---
            Item {
                width: parent.width
                height: PasswordsLook.heroAvatar

                ItemAvatar {
                    id: avatar
                    size: PasswordsLook.heroAvatar
                    name: root.row?.name ?? ""
                    kind: root.row?.kind ?? "login"
                }
                Column {
                    anchors.left: avatar.right
                    anchors.leftMargin: Look.space.lg
                    anchors.right: heroActions.left
                    anchors.rightMargin: Look.space.md
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Look.space.xs

                    Label {
                        width: parent.width
                        role: "headlineLarge"
                        elide: Text.ElideRight
                        text: root.row?.name ?? ""
                    }
                    Label {
                        visible: text !== ""
                        width: parent.width
                        role: "body"
                        color: Theme.onSurfaceVariant
                        elide: Text.ElideRight
                        text: root.row?.host ?? ""
                    }
                }
                Row {
                    id: heroActions
                    anchors.right: parent.right
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Look.space.sm

                    IconButton {
                        visible: !root.deleted && (root.d?.editable ?? false)
                        anchors.verticalCenter: parent.verticalCenter
                        icon: "star"
                        kind: "plain"
                        iconFilled: root.row?.favorite === true
                        contentColor: root.row?.favorite === true ? Theme.yellow : Theme.onSurfaceVariant
                        accessibleName: root.row?.favorite ? "Remove from favourites" : "Add to favourites"
                        onClicked: Passwords.setFavorite(!(root.row?.favorite === true))
                    }
                    Button {
                        visible: !root.deleted && (root.d?.editable ?? false) && !Passwords.private_
                        anchors.verticalCenter: parent.verticalCenter
                        kind: "tonal"
                        icon: "edit"
                        text: "Edit"
                        onClicked: Passwords.startEdit()
                    }
                    Button {
                        visible: root.deleted
                        anchors.verticalCenter: parent.verticalCenter
                        kind: "tonal"
                        icon: "restore_from_trash"
                        text: "Restore"
                        onClicked: Passwords.restore()
                    }
                    IconButton {
                        visible: (root.d?.editable ?? false) && !Passwords.private_
                        anchors.verticalCenter: parent.verticalCenter
                        icon: root.deleted ? "delete_forever" : "delete"
                        kind: "plain"
                        contentColor: Theme.error
                        accessibleName: root.deleted ? "Delete for good" : "Move to Deleted"
                        onClicked: Passwords.remove(root.deleted)
                    }
                }
            }

            // --- Chips ---
            Flow {
                width: parent.width
                spacing: Look.space.sm

                Chip {
                    kind: "surface"
                    icon: "person"
                    text: root.row?.account ?? ""
                }
                Chip {
                    visible: (root.d?.folder ?? "") !== ""
                    kind: "surface"
                    icon: "folder"
                    text: root.d?.folder ?? ""
                }
                Repeater {
                    model: root.d?.collections ?? []

                    Chip {
                        required property string modelData
                        kind: "surface"
                        icon: "folder_shared"
                        text: modelData
                    }
                }
                Chip {
                    visible: text !== ""
                    kind: "tonal"
                    icon: "warning"
                    text: P.warning(root.d ?? {})
                }
                Chip {
                    visible: root.deleted
                    kind: "outline"
                    icon: "delete"
                    text: "Deleted " + P.date(root.d?.deleted ?? "")
                }
            }

            // --- Sign-in ---
            FactGroup {
                visible: root.login || root.row?.kind === "card" || root.row?.kind === "ssh_key" || root.row?.kind === "identity"
                width: parent.width

                FactRow {
                    visible: (root.d?.username ?? "") !== ""
                    width: parent.width
                    key: "User name"
                    value: root.d?.username ?? ""
                    actions: [
                        {
                            icon: "content_copy",
                            name: "Copy the user name",
                            act: "copy:username"
                        }
                    ]
                    onActed: a => root.act(a)
                }
                FactRow {
                    visible: root.login && (root.row?.has_password ?? false)
                    readonly property string shown: Passwords.shown.password ?? ""
                    width: parent.width
                    key: "Password"
                    value: shown !== "" ? shown : root.dots(16)
                    mono: shown !== ""
                    pinned: shown !== ""
                    actions: [
                        {
                            icon: shown !== "" ? "visibility_off" : "visibility",
                            name: shown !== "" ? "Hide" : "Show",
                            act: "show:password"
                        },
                        {
                            icon: "content_copy",
                            name: "Copy the password",
                            act: "copy:password"
                        }
                    ]
                    onActed: a => root.act(a)

                    Chip {
                        visible: (Passwords.shown.password ?? "") !== ""
                        anchors.verticalCenter: parent.verticalCenter
                        kind: "surface"
                        text: "hides in " + PasswordsLook.showFor + " s"
                    }
                    Row {
                        visible: (Passwords.shown.password ?? "") === "" && P.warning(root.d ?? {}) === ""
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: Look.space.xs

                        Icon {
                            anchors.verticalCenter: parent.verticalCenter
                            name: "verified_user"
                            size: Look.icon.sm
                            filled: true
                            color: Theme.green
                        }
                        Label {
                            anchors.verticalCenter: parent.verticalCenter
                            role: "label"
                            color: Theme.green
                            text: "Strong"
                        }
                    }
                }
                FactRow {
                    visible: root.d?.code !== undefined && root.d?.code !== null
                    width: parent.width
                    key: "Verification code"
                    tone: "code"
                    value: {
                        const c = root.d?.code?.code ?? "";
                        return c.length === 6 ? c.slice(0, 3) + " " + c.slice(3) : c;
                    }
                    actions: [
                        {
                            icon: "content_copy",
                            name: "Copy the code",
                            act: "copy:totp"
                        }
                    ]
                    onActed: a => root.act(a)

                    Item {
                        anchors.verticalCenter: parent.verticalCenter
                        width: PasswordsLook.ring
                        height: PasswordsLook.ring

                        Ring {
                            anchors.fill: parent
                            size: PasswordsLook.ring
                            thickness: PasswordsLook.ringStroke
                            value: (root.d?.code?.left ?? 0) / Math.max(1, root.d?.code?.period ?? 30)
                        }
                        Label {
                            anchors.centerIn: parent
                            role: "caption"
                            tabular: true
                            color: Theme.onSurfaceVariant
                            text: root.d?.code?.left ?? ""
                        }
                    }
                }
                Repeater {
                    model: root.d?.passkeys ?? []

                    FactRow {
                        required property var modelData
                        width: parent?.width ?? 0
                        key: "Passkey"
                        value: (modelData.user_name || modelData.rp_id) + (modelData.created ? " · created " + P.date(modelData.created) : "")
                    }
                }
                FactRow {
                    visible: root.row?.kind === "card"
                    width: parent.width
                    key: "Card number"
                    value: Passwords.shown.card_number ?? (root.row?.subtitle ?? "")
                    mono: (Passwords.shown.card_number ?? "") !== ""
                    actions: [
                        {
                            icon: "visibility",
                            name: "Show",
                            act: "show:card_number"
                        },
                        {
                            icon: "content_copy",
                            name: "Copy the number",
                            act: "copy:card_number"
                        }
                    ]
                    onActed: a => root.act(a)
                }
                FactRow {
                    visible: root.row?.kind === "card"
                    width: parent.width
                    key: "Security code"
                    value: Passwords.shown.card_code ?? root.dots(3)
                    actions: [
                        {
                            icon: "visibility",
                            name: "Show",
                            act: "show:card_code"
                        },
                        {
                            icon: "content_copy",
                            name: "Copy the code",
                            act: "copy:card_code"
                        }
                    ]
                    onActed: a => root.act(a)
                }
                FactRow {
                    visible: root.row?.kind === "ssh_key"
                    width: parent.width
                    key: "Fingerprint"
                    value: root.d?.fingerprint ?? ""
                    mono: true
                }
                FactRow {
                    visible: root.row?.kind === "ssh_key"
                    width: parent.width
                    key: "Public key"
                    value: root.row?.subtitle ?? ""
                    actions: [
                        {
                            icon: "content_copy",
                            name: "Copy the public key",
                            act: "copy:public_key"
                        }
                    ]
                    onActed: a => root.act(a)
                }
            }

            // --- Fills on ---
            FactGroup {
                visible: (root.d?.links ?? []).length > 0
                width: parent.width
                title: "Fills on"

                Repeater {
                    model: root.d?.links ?? []

                    FactRow {
                        id: link
                        required property var modelData
                        readonly property bool app: modelData.uri.startsWith("app://")
                        width: parent?.width ?? 0
                        key: app ? "App" : "Website"
                        value: app ? modelData.uri.slice(6) : modelData.uri.replace(/^https?:\/\//, "")

                        Chip {
                            anchors.verticalCenter: parent.verticalCenter
                            kind: "surface"
                            text: link.app ? "window class" : P.ruleText(link.modelData.match)
                        }
                    }
                }
            }

            // --- Notes ---
            FactGroup {
                visible: root.d?.has_notes === true
                width: parent.width
                title: "Notes"

                FactRow {
                    readonly property string text: Passwords.shown.notes ?? ""
                    width: parent.width
                    key: ""
                    value: text !== "" ? text : "Hidden: Show to read them"
                    tone: text !== "" ? "" : "quiet"
                    wrap: text !== ""
                    pinned: true
                    actions: [
                        {
                            icon: text !== "" ? "visibility_off" : "visibility",
                            name: text !== "" ? "Hide" : "Show",
                            act: "show:notes"
                        },
                        {
                            icon: "content_copy",
                            name: "Copy the notes",
                            act: "copy:notes"
                        }
                    ]
                    onActed: a => root.act(a)
                }
            }

            // --- History ---
            FactGroup {
                visible: (root.d?.history ?? 0) > 0
                width: parent.width

                FactRow {
                    width: parent.width
                    key: "Password history"
                    tone: "quiet"
                    value: "Changed " + root.d?.history + (root.d?.history === 1 ? " time" : " times") + (root.d?.password_changed ? " · last on " + P.date(root.d.password_changed) : "")
                    pinned: true
                    actions: [
                        {
                            icon: Passwords.historyOpen ? "expand_less" : "chevron_right",
                            name: "Earlier passwords",
                            act: "history"
                        }
                    ]
                    onActed: Passwords.loadHistory()
                }
                Repeater {
                    model: Passwords.historyOpen ? Passwords.history : []

                    FactRow {
                        id: old
                        required property var modelData
                        property bool open: false
                        width: parent?.width ?? 0
                        key: P.date(modelData.date)
                        value: open ? modelData.password : root.dots(12)
                        mono: open
                        actions: [
                            {
                                icon: open ? "visibility_off" : "visibility",
                                name: open ? "Hide" : "Show",
                                act: "toggle"
                            }
                        ]
                        onActed: open = !open
                    }
                }
            }

            Label {
                width: parent.width
                role: "bodySmall"
                color: Theme.outline
                wrapMode: Text.Wrap
                text: {
                    const parts = [];
                    if (root.d?.created)
                        parts.push("Created " + P.date(root.d.created));
                    if (root.d?.revised)
                        parts.push("Modified " + P.date(root.d.revised));
                    parts.push((root.row?.account ?? "") + (root.d?.server ? " on " + root.d.server : ""));
                    return parts.join(" · ");
                }
            }
        }
    }

    Column {
        visible: root.d === null
        anchors.centerIn: parent
        spacing: Look.space.sm

        Icon {
            anchors.horizontalCenter: parent.horizontalCenter
            name: "key"
            size: Look.icon.xl
            color: Theme.outline
        }
        Label {
            anchors.horizontalCenter: parent.horizontalCenter
            role: "title"
            color: Theme.onSurfaceVariant
            text: Passwords.private_ ? "Hidden while sharing" : "Pick an item"
        }
    }
}
