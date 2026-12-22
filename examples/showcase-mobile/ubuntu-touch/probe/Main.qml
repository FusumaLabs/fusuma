// Confined Qt shell probe. This does not load Fusuma or test its renderer.
import QtQuick 2.12
import QtQuick.Controls 2.12
import QtQuick.Window 2.12

ApplicationWindow {
    id: root
    visible: true
    width: 400
    height: 720
    title: "Fusuma shell probe (not showcase)"
    property int tapCount: 0
    property int activationCount: 0
    onActiveChanged: {
        if (active) activationCount += 1
    }

    ScrollView {
        anchors.fill: parent
        contentWidth: availableWidth
        Column {
            width: parent.width
            spacing: 16
            padding: 16
            Label {
                width: parent.width - 32
                wrapMode: Text.Wrap
                text: "Ubuntu Touch confined Qt probe — this is not Fusuma. Record observations; no result is automatically marked passed."
            }
            Label { text: "Window: " + root.width + " × " + root.height }
            Label { text: "Active: " + root.active + "; activations: " + root.activationCount }
            Button {
                text: "Tap count: " + root.tapCount
                onClicked: root.tapCount += 1
            }
            Label { text: "Keyboard and composition (text stays local):" }
            TextField {
                width: parent.width - 32
                placeholderText: "Tap to type; test composition"
            }
            Label {
                width: parent.width - 32
                wrapMode: Text.Wrap
                text: "Try rotation, tap, keyboard input, background and resume. This view does not test native Wayland access, winit, accessibility or Fusuma."
            }
        }
    }
}
