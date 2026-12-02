pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."

// The bubble's one-time suggestion (114, SG1): a rule above it, then
// "Only <account> in <app>?" with "Use only <account>" and "Not here".
// Clicks only, so the bubble's keys stay as they are.
//   account, app; answered(choice): "suggest:yes" | "suggest:no"
Column {
    id: root

    property string account: ""
    property string app: ""
    signal answered(string choice)

    Rectangle {
        width: root.width
        height: 1
        color: Look.surfaceColor("highest")
    }
    Item {
        width: root.width
        height: Look.control.sm

        Icon {
            id: sparkle
            x: Look.space.md
            anchors.verticalCenter: parent.verticalCenter
            name: "auto_awesome"
            size: Look.icon.sm
            color: Theme.tertiary
        }
        Label {
            anchors.left: sparkle.right
            anchors.leftMargin: Look.space.sm
            anchors.right: answers.left
            anchors.rightMargin: Look.space.sm
            anchors.verticalCenter: parent.verticalCenter
            role: "bodySmall"
            color: Theme.onSurfaceVariant
            elide: Text.ElideRight
            text: "Only " + root.account + " in " + (root.app || "this app") + "?"
        }
        Row {
            id: answers
            anchors.right: parent.right
            anchors.rightMargin: Look.space.sm
            anchors.verticalCenter: parent.verticalCenter
            spacing: Look.space.md

            Repeater {
                model: [["Use only " + root.account, "suggest:yes"], ["Not here", "suggest:no"]]

                Label {
                    id: answer
                    required property var modelData
                    role: "label"
                    color: Theme.primary
                    text: modelData[0]

                    MouseArea {
                        anchors.fill: parent
                        cursorShape: Qt.PointingHandCursor
                        onClicked: root.answered(answer.modelData[1])
                    }
                }
            }
        }
    }
}
