import QtQuick
import QtQuick.Window
import qs.Commons
import qs.Commons as Commons
import qs.Ui

Window {
  id: root
  objectName: "quotaPopupWindow"
  visible: false
  transientParent: null
  color: "transparent"
  flags: Qt.ToolTip | Qt.FramelessWindowHint | Qt.WindowDoesNotAcceptFocus
  readonly property int shadowTopPadding: Style.popupShadowTop
  readonly property real cardWidth: Math.min(Style.space(380), Screen.width - Style.gapsOut * 2 - Style.popupShadowExtent * 2)
  readonly property real cardHeight: Math.min(body.implicitHeight + surface.contentTopInset + surface.contentBottomInset,
    Screen.height - Math.max(0, ShellBridge.barHeight + Style.gapsOut - shadowTopPadding) - Style.gapsOut
      - Style.popupShadowTop - Style.popupShadowBottom)
  readonly property rect inputRect: Qt.rect(surface.x, surface.y, surface.width, surface.height)
  width: cardWidth + Style.popupShadowExtent * 2
  height: cardHeight + Style.popupShadowTop + Style.popupShadowBottom

  PopupShadow {
    x: surface.x
    y: surface.y
    width: surface.width
    height: surface.height
    radius: surface.radius
  }

  BorderSurface {
    id: surface
    x: Style.popupShadowExtent
    y: Style.popupShadowTop
    width: root.cardWidth
    height: root.cardHeight
    color: "transparent"
    surfaceColor: Commons.Color.popups.background
    continuousCorners: true
    radius: Style.windowCornerRadius
    padding: Style.spacing.popupPadding
    borderSpec: Border.surfaceSpec("popups", "border", Commons.Color.popups.border, Math.max(1, Style.space(1)))

    HoverHandler {
      onHoveredChanged: QuotaPopupController.setHovered(hovered)
    }

    Flickable {
      anchors.fill: parent
      anchors.leftMargin: surface.contentLeftInset
      anchors.rightMargin: surface.contentRightInset
      anchors.topMargin: surface.contentTopInset
      anchors.bottomMargin: surface.contentBottomInset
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
                text: "重置 " + quotaRow.modelData.countdown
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
