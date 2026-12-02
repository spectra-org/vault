pragma ComponentBehavior: Bound

import Quickshell
import Quickshell.Io
import Quickshell.Hyprland
import Quickshell.Wayland
import QtQuick
import "../../core"
import "../../modules/vault"
import "vault"
import "vault/sheets"

// The sheets app's design root (shell/vault-sheets.qml).
// First makes sure it is the only one (an older one stays, this one
// quits). Then: the first open sheet over a scrim on the focused monitor
// (an overlay layer surface with the keyboard while it shows; Esc cancels,
// Enter takes the default action; the others wait in line).
// It quits when no sheet
// has shown for 30 s, and as soon as its sheets are done once a secret was
// typed in it (inferred: the process that held a password does not linger).
Scope {
    id: root

    property bool mine: false
    readonly property var sheet: SheetsLink.current
    readonly property var bubble: SheetsLink.bubble
    readonly property var hint: SheetsLink.hint
    readonly property var saveLogin: SheetsLink.saveLogin
    readonly property bool busy: sheet !== null || bubble !== null || hint !== null || saveLogin !== null
    // Autofill on: it stays for the bubbles (a start costs a
    // second), except right after a secret was typed in it.
    readonly property bool idle: !busy && SheetsLink.vault?.autofill !== true

    // --- One instance ---------------------------------------------------------

    FileView {
        id: cmdline
        path: "/proc/self/cmdline"
        blockLoading: true
    }
    readonly property string qs: (cmdline.text() ?? "").split("\0")[0] || "qs"
    readonly property string entry: Quickshell.shellDir.replace(/\/+$/, "") + "/vault-sheets.qml"
    Process {
        id: list
        command: [root.qs, "list", "-p", root.entry, "-j"]
        stdout: StdioCollector {
            id: listOut
        }
        onExited: code => {
            let all = [];
            try {
                all = code === 0 ? JSON.parse(listOut.text) : [];
            } catch (e) {
                all = [];
            }
            const me = Quickshell.processId;
            const mineI = all.find(i => i.pid === me);
            const key = i => [String(i.launch_time ?? ""), Number(i.pid ?? 0)];
            const older = all.filter(i => {
                if (i.pid === me || mineI === undefined)
                    return false;
                const a = key(i), b = key(mineI);
                return a[0] < b[0] || (a[0] === b[0] && a[1] < b[1]);
            });
            if (older.length > 0) {
                console.log("vault sheets: another sheets app runs (pid " + older[0].pid + "); quitting");
                Qt.quit();
                return;
            }
            root.mine = true;
        }
    }
    Component.onCompleted: {
        // vault.toml [theme] / [look] would go here; Spectra's theme.json
        // (ThemeFile) is the theme while Spectra runs.
        list.running = true;
    }

    IpcHandler {
        target: "vaultsheets"
        function quit(): void {
            Qt.quit();
        }
    }

    // --- Quitting ---------------------------------------------------------------

    Timer {
        interval: 30000
        running: root.idle
        onTriggered: {
            console.log("vault sheets: nothing to ask for 30 s; quitting");
            Qt.quit();
        }
    }
    onBusyChanged: {
        if (!busy && SheetsLink.typedSecret)
            quitSoon.restart();
    }
    // Lets the last answer leave the socket first.
    Timer {
        id: quitSoon
        interval: 300
        onTriggered: if (!root.busy)
            Qt.quit()
    }

    // --- The sheet ---------------------------------------------------------------

    LazyLoader {
        active: root.mine && root.sheet !== null

        PanelWindow {
            id: win

            screen: Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? Quickshell.screens[0] ?? null
            anchors.top: true
            anchors.bottom: true
            anchors.left: true
            anchors.right: true
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "spectra-vault-sheet"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.Exclusive
            color: "transparent"

            Rectangle {
                anchors.fill: parent
                color: Theme.surfaceContainerLowest
                opacity: VaultLook.scrim * shown.value

                QtObject {
                    id: shown
                    property real value: 0
                    Behavior on value {
                        SmallAnim {}
                    }
                    Component.onCompleted: value = 1
                }
            }

            SheetHost {
                id: host
                anchors.centerIn: parent
                focus: true
                sheet: root.sheet
                vault: SheetsLink.vault
                busy: SheetsLink.currentBusy
                opacity: shown.value
                scale: 0.96 + 0.04 * shown.value
                onAnswered: a => {
                    const id = root.sheet?.id;
                    if (id === undefined)
                        return;
                    SheetsLink.answer(id, a);
                    // A cancel or a choice closes it at once (the service
                    // confirms with sheet_gone); a typed secret waits for
                    // the check (busy): a wrong one comes back as the same
                    // sheet with its error.
                    if (!a.ok || (a.secret ?? "") === "")
                        SheetsLink.drop(id);
                }
            }
            Component.onCompleted: host.forceActiveFocus()
        }
    }

    // --- The save offer (SV1, 115) ---------------------------------------------

    // Gone on its answer at once (an error comes back as the same sheet).
    LazyLoader {
        active: root.mine && root.saveLogin !== null

        SaveLoginWindow {
            sheet: root.saveLogin
            focusedScreen: Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? null
            onAnswered: a => {
                const id = root.saveLogin?.id;
                if (id === undefined)
                    return;
                SheetsLink.answer(id, a);
                SheetsLink.saveLogin = null;
            }
        }
    }

    // --- The autofill bubble ----------------------------------

    // Under the field (above it when there is no room below), on the screen
    // the field is on; a layer surface without the keyboard, so the app's
    // field keeps it, unless the fill key asked (`keyboard`) or the vault is
    // locked (a click on the PIN boxes gives it the keyboard then).
    LazyLoader {
        active: root.mine && root.bubble !== null

        PanelWindow {
            id: bw

            readonly property var b: root.bubble
            readonly property var scr: Quickshell.screens.find(s => (b?.x ?? 0) >= s.x && (b?.x ?? 0) < s.x + s.width && (b?.y ?? 0) >= s.y && (b?.y ?? 0) < s.y + s.height) ?? Quickshell.screens[0] ?? null
            readonly property int lx: (b?.x ?? 0) - (scr?.x ?? 0)
            readonly property int ly: (b?.y ?? 0) - (scr?.y ?? 0)
            readonly property bool up: ly + (b?.h ?? 0) + bubble.implicitHeight + Look.space.sm > (scr?.height ?? 0)
            readonly property bool locked: (b?.locked ?? "") !== ""

            screen: scr
            anchors.top: true
            anchors.left: true
            margins.left: Math.max(0, Math.min(lx, (scr?.width ?? 0) - implicitWidth))
            margins.top: up ? Math.max(0, ly - implicitHeight - Look.space.xs) : ly + (b?.h ?? 0) + Look.space.xs
            implicitWidth: bubble.implicitWidth
            implicitHeight: bubble.implicitHeight
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "spectra-vault-autofill"
            WlrLayershell.keyboardFocus: (b?.keyboard ?? false) ? WlrKeyboardFocus.Exclusive : locked ? WlrKeyboardFocus.OnDemand : WlrKeyboardFocus.None
            color: "transparent"

            AutofillBubble {
                id: bubble
                anchors.fill: parent
                focus: true
                sheet: bw.b
                up: bw.up
                busy: SheetsLink.busy[bw.b?.id] === true
                notchX: Math.max(Look.space.xl, bw.lx - bw.margins.left + Look.space.xl)
                onAnswered: a => {
                    const id = bw.b?.id;
                    if (id !== undefined)
                        SheetsLink.answer(id, a);
                }
                // The keyboard is the bubble's only while it keeps it:
                // another surface taking it (the launcher, a click into
                // the app) closes it, so it never hands the keyboard back
                // on its own.
                property bool hadKeyboard: false
                readonly property bool hasKeyboard: Window.active
                onHasKeyboardChanged: {
                    if (hasKeyboard)
                        hadKeyboard = true;
                    else if (hadKeyboard)
                        answered({
                            ok: false
                        });
                }
            }
            Component.onCompleted: bubble.forceActiveFocus()
        }
    }

    // --- A short note (the fill key with nothing to fill) -----------------------
    // Under the top edge of the focused monitor; no keyboard, no scrim.
    LazyLoader {
        active: root.mine && root.hint !== null

        PanelWindow {
            screen: Quickshell.screens.find(s => s.name === Hyprland.focusedMonitor?.name) ?? Quickshell.screens[0] ?? null
            anchors.top: true
            margins.top: Look.space.xl
            implicitWidth: note.width + 2 * Look.shadowRoom
            implicitHeight: note.height + 2 * Look.shadowRoom
            exclusionMode: ExclusionMode.Ignore
            WlrLayershell.layer: WlrLayer.Overlay
            WlrLayershell.namespace: "spectra-vault-hint"
            WlrLayershell.keyboardFocus: WlrKeyboardFocus.None
            color: "transparent"

            HintSheet {
                id: note
                x: Look.shadowRoom
                y: Look.shadowRoom
                text: root.hint?.text ?? ""
            }
        }
    }
}
