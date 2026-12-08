import QtQuick
import qs.Commons
import qs.Commons as Commons

Item {
  id: root

  property QtObject bar: null
  property string moduleName: ""
  property string panelId: ""
  property var settings: ({})
  property alias controller: panelController

  readonly property bool opened: (typeof ShellBridge !== "undefined" && ShellBridge && panelId !== "")
    ? (ShellBridge.activePanel === panelId)
    : panelController.open
  readonly property color barForeground: bar ? bar.foreground : Commons.Color.foreground

  function open() {
    if (typeof ShellBridge !== "undefined" && ShellBridge && panelId !== "") ShellBridge.openPanel(panelId)
    else panelController.show()
  }

  function close() {
    if (typeof ShellBridge !== "undefined" && ShellBridge && panelId !== "") ShellBridge.closePanel()
    else panelController.hide()
  }

  function toggle() {
    opened ? close() : open()
  }

  function switchPanel(direction) {
    if (typeof ShellBridge !== "undefined" && ShellBridge) return ShellBridge.switchPanel(direction)
    return false
  }

  function setting(name, fallback) {
    var value = settings ? settings[name] : undefined
    return value === undefined || value === null ? fallback : value
  }

  PanelController {
    id: panelController
  }
}
