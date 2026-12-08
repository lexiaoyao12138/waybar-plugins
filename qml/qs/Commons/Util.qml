pragma Singleton
import QtQuick

QtObject {
  id: root

  function itemContainsPoint(target, source, x, y) {
    if (!target || !target.contains(target.mapFromItem(source, x, y))) return false
    for (var item = target; item; item = item.parent) {
      if (!item.visible || item.opacity === 0 || !item.enabled) return false
      if (item.clip && !item.contains(item.mapFromItem(source, x, y))) return false
    }
    return true
  }

  function clamp(value, min, max) {
    var n = Number(value)
    if (!isFinite(n)) return min
    return Math.max(min, Math.min(max, n))
  }

  function clampAlpha(value) {
    return clamp(value, 0, 1)
  }

  function wheelSteps(accumulator, delta) {
    delta = Math.max(-120, Math.min(120, delta))
    if (accumulator * delta < 0) accumulator = 0
    var total = accumulator + delta
    var steps = total < 0 ? Math.ceil(total / 120) : Math.floor(total / 120)
    return { steps: steps, remainder: total - steps * 120 }
  }

  function alpha(c, opacity) {
    var a = clampAlpha(opacity)
    if (!c) return Qt.rgba(0, 0, 0, a)
    if (typeof c === "string") c = Qt.color(c)
    return Qt.rgba(c.r, c.g, c.b, a)
  }

  function shellQuote(value) {
    return "'" + String(value || "").replace(/'/g, "'\\''") + "'"
  }

  function execDetached(command) {
    if (typeof ShellBridge !== "undefined" && ShellBridge) ShellBridge.execDetached(command)
  }

  function execArgv(argv) {
    if (typeof ShellBridge !== "undefined" && ShellBridge) ShellBridge.execArgv(argv)
  }

  function readingKey(event, vim) {
    var key = event.key
    if (vim && (key === Qt.Key_H || event.text === "h")) key = Qt.Key_Left
    else if (vim && (key === Qt.Key_L || event.text === "l")) key = Qt.Key_Right
    if (I18n.rightToLeft) {
      if (key === Qt.Key_Left) return Qt.Key_Right
      if (key === Qt.Key_Right) return Qt.Key_Left
    }
    return key
  }
}
