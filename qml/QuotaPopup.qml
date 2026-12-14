import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

Item {
  id: root
  readonly property rect inputRect: panel.inputRect
  readonly property bool presented: panel.presented

  KeyboardPanel {
    id: panel
    objectName: "quotaPanel"
    open: QuotaPopupController.opened
    centerOnBar: true
    focusTarget: loadedContent
    contentRequested: true
    contentWidth: fittedContentWidth(Style.space(380))
    contentHeight: fittedContentHeight(loadedContentHeight)

    content: PanelKeyCatcher {
      implicitHeight: body.implicitHeight
      onCloseRequested: QuotaPopupController.close()
      onTabRequested: function(direction) { ShellBridge.switchPanel(direction) }
      onTextKey: function(text) {
        if (text === "r" || text === "R") QuotaPopupController.refresh()
      }
      Flickable {
        anchors.fill: parent
        contentHeight: body.implicitHeight
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height

        Column {
          id: body
          width: parent.width
          spacing: Style.space(12)
          Row {
            width: parent.width
            spacing: Style.space(8)
            Text {
              width: parent.width - refreshButton.width - closeButton.width - parent.spacing * 2
              anchors.verticalCenter: parent.verticalCenter
              text: QuotaPopupController.title
              textFormat: Text.PlainText
              wrapMode: Text.Wrap
              color: Commons.Color.foreground
              font.family: Style.font.family
              font.pixelSize: Style.font.body
              font.bold: true
            }
            PanelActionButton {
              id: refreshButton
              iconText: "󰑐"
              tooltipText: "刷新额度"
              foreground: Commons.Color.foreground
              onClicked: QuotaPopupController.refresh()
            }
            PanelActionButton {
              id: closeButton
              objectName: "quotaCloseButton"
              iconText: "󰅖"
              tooltipText: "关闭详情"
              foreground: Commons.Color.foreground
              onClicked: QuotaPopupController.close()
            }
          }
          PanelSeparator { width: parent.width }
          Repeater {
            model: QuotaPopupController.windows
            delegate: Column {
              id: quotaRow
              required property var modelData
              required property int index
              width: body.width
              spacing: Style.space(8)
              readonly property real fraction: Math.max(0, Math.min(1, modelData.remaining / 100))
              Text {
                width: parent.width
                visible: text.length > 0
                text: quotaRow.index === 0 || QuotaPopupController.windows[quotaRow.index - 1].group !== quotaRow.modelData.group
                  ? quotaRow.modelData.group : ""
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: Commons.Color.foreground
                font.family: Style.font.family
                font.pixelSize: Style.font.bodySmall
              }
              Item {
                width: parent.width
                height: Math.max(windowLabel.implicitHeight, resetLabel.implicitHeight)
                Text {
                  id: windowLabel
                  anchors.left: parent.left
                  text: quotaRow.modelData.minutes === 10080 ? "周额度" : quotaRow.modelData.label
                  color: Commons.Color.foreground
                  font.family: Style.font.family
                  font.pixelSize: Style.font.bodySmall
                }
                Text {
                  id: resetLabel
                  objectName: "quotaCountdown" + quotaRow.index
                  anchors.right: parent.right
                  text: "重置 " + QuotaPopupController.countdownText(quotaRow.modelData.resetsAt,
                    quotaRow.modelData.minutes, QuotaPopupController.now)
                  color: Commons.Color.foreground
                  font.family: Style.font.family
                  font.pixelSize: Style.font.bodySmall
                }
              }
              Rectangle {
                id: track
                objectName: "quotaProgress" + quotaRow.index
                property real remaining: quotaRow.modelData.remaining
                width: parent.width
                height: Style.space(24)
                radius: height / 2
                color: Qt.rgba(Commons.Color.foreground.r, Commons.Color.foreground.g, Commons.Color.foreground.b, 0.12)
                Rectangle {
                  width: parent.width * quotaRow.fraction
                  height: parent.height
                  radius: height / 2
                  visible: width > 0
                  color: quotaRow.modelData.minutes === 10080 ? "#8dbfb2" : "#a5b4df"
                }
                Text {
                  id: percentLabel
                  anchors.centerIn: parent
                  text: "剩余 " + Number(quotaRow.modelData.remaining.toFixed(1)) + "%"
                  color: Commons.Color.foreground
                  font.family: Style.font.family
                  font.pixelSize: Style.font.bodySmall
                  font.bold: true
                }
                Item {
                  width: parent.width * quotaRow.fraction
                  height: parent.height
                  clip: true
                  Text {
                    width: track.width
                    height: track.height
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    text: percentLabel.text
                    color: "#1a1b26"
                    font: percentLabel.font
                  }
                }
              }
            }
          }
          Text {
            objectName: "quotaDetails"
            width: parent.width
            text: QuotaPopupController.details
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: Commons.Color.foreground
            font.family: Style.font.family
            font.pixelSize: Style.font.bodySmall
            lineHeight: 1.3
          }
        }
      }
    }
  }
}
