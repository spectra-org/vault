pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../../../../modules/accounts/accounts.js" as Accounts
import "../../blocks"
import "../../accounts"
import "../.."
import ".."
import "../sheets"

// Adding a vault account, or signing one in again (the
// accounts kit's numbered steps): 1 Server (bitwarden.com, bitwarden.eu or
// a self-hosted address), 2 Sign in (email, master password, a name),
// 3 Verify (the second factor or the emailed new-device code, as the
// service's sign-in asks), 4 Done (set a PIN?). The master password and
// codes are typed here, in the sheets app, and sent once
// (`account_add` / `account_login` / `account_answer`).
//   again: an account to sign in again (null: a new one)
//   finished(name, pin): done (pin: the user wants to set a PIN now)
//   cancelled()
AccountAddFrame {
    id: root

    signal finished(string name, bool pin)

    property string server: "bitwarden.com"
    readonly property string name: again ? again.name : (nameField.text.trim() || "personal")
    readonly property var signin: VaultAccounts.signin?.account === name ? VaultAccounts.signin : null
    readonly property string serverText: server === "self" ? urlField.text.trim() : server

    // 1 server, 2 sign in, 3 verify, 4 done.
    step: again ? 2 : 1
    labels: again ? ["Sign in", "Verify", "Done"] : ["Server", "Sign in", "Verify", "Done"]
    shownStep: again ? step - 1 : step
    stepsAgain: false
    title: step === 1 ? "Where is your vault?" : step === 2 ? "Sign in to " + (again ? (again.server || again.name) : serverText || "your vault") : step === 3 ? "Two-step login" : name + " is ready"
    stage: step + (signin?.step ?? "")
    ready: !busy && (step !== 3 || signin?.step !== "choose") && (step !== 1 || serverText !== "") && (step !== 2 || again !== null || emailField.text.trim() !== "")
    backText: step === 4 ? "Later" : step === 2 && !again && !busy ? "Back" : "Cancel"
    primaryText: step === 1 ? "Next" : step === 2 ? "Sign in" : step === 3 ? "Verify" : "Set a PIN"
    onNextPressed: next()
    onBackPressed: back()

    onSigninChanged: {
        if (!signin || (!busy && step !== 3))
            return;
        const s = signin.step;
        if (s === "done") {
            busy = false;
            step = 4;
        } else if (s === "error") {
            busy = false;
            error = VaultAccounts.errorText(signin.error ?? "");
            if (step === 3 && (signin.error ?? "") !== "code")
                step = 2;
        } else if (s === "code" || s === "choose" || s === "secret") {
            busy = false;
            step = 3;
        }
    }

    function submit(): void {
        error = "";
        const pw = passField.take();
        if (pw === "") {
            error = "Type your master password";
            return;
        }
        busy = true;
        SheetsLink.typedSecret = true;
        const form = {
            kind: "bitwarden",
            name: name,
            server: again ? (again.url || again.server) : serverText,
            email: again ? again.email : emailField.text.trim(),
            password: pw
        };
        const cb = r => {
            if (!r.ok) {
                busy = false;
                error = VaultAccounts.errorText(r.error ?? "");
            }
        };
        if (again)
            VaultAccounts.login(again.name, form, cb);
        else
            VaultAccounts.add(form, cb);
    }
    function verify(): void {
        error = "";
        const s = root.signin;
        let a;
        if (s?.step === "secret") {
            const v = secretField.take();
            if (v === "")
                return;
            a = {
                field: s.field ?? "password",
                secret: v
            };
        } else {
            const c = codeField.text.trim();
            codeField.text = "";
            if (c === "")
                return;
            a = {
                code: c
            };
        }
        busy = true;
        VaultAccounts.answer(a, r => {
            if (!r.ok) {
                busy = false;
                error = VaultAccounts.errorText(r.error ?? "");
            }
        });
    }
    function next(): void {
        if (step === 1) {
            error = "";
            step = 2;
        } else if (step === 2)
            submit();
        else if (step === 3)
            verify();
        else
            finished(name, true);
    }
    function back(): void {
        if (step === 4)
            finished(name, false);
        else if (step === 2 && !again && !busy)
            step--;
        else
            cancel();
    }
    function cancel(): void {
        passField.take();
        if (busy || step === 3)
            VaultAccounts.cancel();
        busy = false;
        root.cancelled();
    }

    // 1 · The server.
    Column {
        visible: root.step === 1
        width: parent.width
        spacing: Look.space.sm

        Repeater {
            model: [
                {
                    id: "bitwarden.com",
                    icon: "cloud",
                    text: "bitwarden.com",
                    body: "Bitwarden's US cloud"
                },
                {
                    id: "bitwarden.eu",
                    icon: "cloud",
                    text: "bitwarden.eu",
                    body: "Bitwarden's EU cloud"
                },
                {
                    id: "self",
                    icon: "dns",
                    text: "Self-hosted",
                    body: "Vaultwarden or Bitwarden on your own server"
                }
            ]

            AccountKindTile {
                required property var modelData
                width: root.formWidth
                height: Look.control.lg + Look.space.md
                kind: modelData.id
                icon: modelData.icon
                title: modelData.text
                body: modelData.body
                selected: root.server === modelData.id
                onClicked: {
                    root.server = modelData.id;
                    root.flow.chose(modelData.id !== "self");
                }
            }
        }
        Field {
            id: urlField
            visible: root.server === "self"
            width: parent.width
            fill: Theme.surfaceContainerHighest
            icon: "link"
            placeholder: "https://vault.example.org"
        }
    }

    // 2 · Email, master password, name.
    Column {
        visible: root.step === 2
        width: parent.width
        spacing: Look.space.md

        Field {
            id: emailField
            visible: !root.again
            width: parent.width
            fill: Theme.surfaceContainerHighest
            icon: "mail"
            placeholder: "Email"
        }
        SecretField {
            id: passField
            width: parent.width
            icon: "password"
            placeholder: "Master password"
            fill: Theme.surfaceContainerHighest
            error: root.error !== ""
        }
        Field {
            id: nameField
            visible: !root.again
            width: parent.width
            fill: Theme.surfaceContainerHighest
            icon: "badge"
            placeholder: "Name in Spectra (personal, work…)"
        }
        Label {
            width: parent.width
            role: "bodySmall"
            color: Theme.outline
            wrapMode: Text.Wrap
            text: "The master password never leaves the vault service; only the key made from it goes to the server."
        }
    }

    // 3 · The second factor, the new-device code, or a secret.
    Column {
        visible: root.step === 3
        width: parent.width
        spacing: Look.space.md

        Segmented {
            visible: root.signin?.step === "choose"
            width: parent.width
            equal: true
            interactive: true
            options: (root.signin?.options ?? []).map(o => ({
                        icon: "",
                        text: o === "authenticator" ? "Authenticator" : o === "email" ? "Email code" : o
                    }))
            current: -1
            onPicked: i => {
                root.busy = true;
                VaultAccounts.answer({
                    choice: root.signin.options[i]
                }, null);
            }
        }
        Field {
            id: codeField
            visible: root.signin?.step === "code"
            width: parent.width
            fill: Theme.surfaceContainerHighest
            icon: "pin"
            placeholder: root.signin?.code_kind === "email" ? "The code from the email" : root.signin?.code_kind === "device" ? "The new-device code from the email" : "The code from your authenticator app"
            // Six digits typed or pasted: sent without Enter.
            onTextChanged: if (!root.busy && ["totp", "email"].includes(root.signin?.code_kind) && Accounts.fullCode(text))
                root.verify()
        }
        SecretField {
            id: secretField
            visible: root.signin?.step === "secret"
            width: parent.width
            placeholder: root.signin?.label ?? "Master password"
            fill: Theme.surfaceContainerHighest
        }
        Label {
            visible: text !== ""
            width: parent.width
            role: "bodySmall"
            color: Theme.outline
            wrapMode: Text.Wrap
            text: root.signin?.hint ?? ""
        }
        Item {
            visible: root.signin?.step === "code" && (root.signin?.code_kind === "email" || root.signin?.code_kind === "device")
            width: sendLabel.implicitWidth
            height: sendLabel.implicitHeight

            Label {
                id: sendLabel
                role: "bodyStrong"
                color: Theme.primary
                text: "Send again"
            }
            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: VaultAccounts.answer({
                    choice: "send"
                }, null)
            }
        }
    }

    // 4 · Done.
    Column {
        visible: root.step === 4
        width: parent.width
        spacing: Look.space.md

        SheetTile {
            anchors.horizontalCenter: parent.horizontalCenter
            icon: "check_circle"
            good: true
        }
        Label {
            width: parent.width
            horizontalAlignment: Text.AlignHCenter
            role: "body"
            color: Theme.onSurfaceVariant
            wrapMode: Text.Wrap
            text: {
                const n = VaultAccounts.find(root.name)?.items ?? 0;
                return (n > 0 ? n + " items synced. " : "") + "Set a PIN for quicker unlocks?";
            }
        }
    }
}
