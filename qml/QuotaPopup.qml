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
            width: parent.width - refreshButton.width - parent.spacing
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
        }
        PanelSeparator { width: parent.width }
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
