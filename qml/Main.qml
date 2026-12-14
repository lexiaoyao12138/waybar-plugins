import QtQuick
import QtQuick.Window
import qs.Commons
import qs.Ui
import qs.Commons as Commons
import "../plugins/clock/qml" as ClockPanelNs
import "../plugins/audio/qml" as AudioPanelNs
import "../plugins/network/qml" as NetworkPanelNs
import "../plugins/weather/qml" as WeatherPanelNs

Window {
  id: overlayWindow

  visible: false
  color: "transparent"
  flags: Qt.FramelessWindowHint
  readonly property int panelTopPadding: Math.min(ShellBridge.barHeight, Style.popupShadowTop)

  readonly property int closeAnimationDuration: Style.duration(120)

  QtObject {
    id: barThemeProxy
    readonly property color foreground: Commons.Color.foreground
    readonly property color background: Commons.Color.background
    readonly property color urgent: Commons.Color.urgent
    readonly property color accent: Commons.Color.accent
    readonly property color barForeground: Commons.Color.foreground
    readonly property string fontFamily: Style.font.family
    readonly property string position: "top"
    readonly property int barSize: Style.bar.sizeHorizontal
  }

  Item {
    anchors.fill: parent
    anchors.topMargin: overlayWindow.panelTopPadding

    QuotaPopup {
      id: quotaPanel
      anchors.fill: parent
    }

    ClockPanelNs.Panel {
      id: clockPanel
      anchors.fill: parent
      bar: barThemeProxy
    }

    AudioPanelNs.Panel {
      id: audioPanel
      anchors.fill: parent
      bar: barThemeProxy
    }

    NetworkPanelNs.Panel {
      id: networkPanel
      anchors.fill: parent
      bar: barThemeProxy
    }

    WeatherPanelNs.Panel {
      id: weatherPanel
      anchors.fill: parent
      bar: barThemeProxy
    }
  }
}
