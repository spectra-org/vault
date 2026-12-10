import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."
import "../../../../modules/vault/sheets.js" as S

// FV2's check inside a sheet (PK1, PN1, the bubble's inline unlock): the
// small print beside the headline ("Touch the reader to save", the tries
// left) and a link to type instead. The service runs the reader; this only
// shows its state.
//   finger: the sheet's `finger`; verb: "continue", "save", "fill"
//   link: the link's words ("Use PIN"); "" hides it
//   typeChosen(): the link was clicked
Row {
    id: root

    property var finger: null
    property string verb: "continue"
    property string link: ""

    signal typeChosen

    spacing: Look.space.lg

    FingerDisc {
        anchors.verticalCenter: parent.verticalCenter
        size: VaultLook.fingerDiscSmall
        mode: root.finger?.state ?? "waiting"
    }
    Column {
        anchors.verticalCenter: parent.verticalCenter
        width: root.width - VaultLook.fingerDiscSmall - root.spacing
        spacing: Look.space.xs

        Label {
            width: parent.width
            role: "bodyStrong"
            wrapMode: Text.Wrap
            color: root.finger?.state === "no_match" ? Theme.error : root.finger?.state === "matched" ? Theme.green : Theme.onSurface
            text: [S.fingerTitle(root.finger, root.verb), S.fingerTries(root.finger)].filter(s => s).join(" · ")
        }
        SheetLink {
            visible: root.link !== "" && root.finger?.state !== "matched"
            text: root.link
            onClicked: root.typeChosen()
        }
    }
}
