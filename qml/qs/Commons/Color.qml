pragma Singleton
import QtQuick
import "BorderGeometry.js" as Geometry

QtObject {
  id: root

  readonly property color foreground: (typeof ShellBridge !== "undefined" && ShellBridge)
    ? Qt.color(ShellBridge.themeForeground) : Qt.color("#a9b1d6")
  readonly property color background: (typeof ShellBridge !== "undefined" && ShellBridge)
    ? Qt.color(ShellBridge.themeBackground) : Qt.color("#1a1b26")
  readonly property color accent: (typeof ShellBridge !== "undefined" && ShellBridge)
    ? Qt.color(ShellBridge.themeAccent) : Qt.color("#7aa2f7")
  readonly property color urgent: (typeof ShellBridge !== "undefined" && ShellBridge)
    ? Qt.color(ShellBridge.themeUrgent) : Qt.color("#f7768e")
  readonly property color muted: (typeof ShellBridge !== "undefined" && ShellBridge)
    ? Qt.color(ShellBridge.themeMuted) : Qt.color("#565f89")

  property var shellValues: ({
    "popups.border-alpha": "0.32"
  })

  function pick(key, fallback) {
    var v = shellValues[key]
    return (typeof v === "string" && v.length > 0) ? v : fallback
  }

  function pickAlpha(key, fallback) {
    var v = shellValues[key]
    if (typeof v !== "string" || v.length === 0) return fallback
    var n = Number(v)
    return isFinite(n) ? Util.clampAlpha(n) : fallback
  }

  function firstColorToken(value) {
    var parts = String(value || "").replace(/^\s+|\s+$/g, "").split(/\s+/)
    for (var i = 0; i < parts.length; i++) {
      if (!parts[i].match(/^-?\d+(?:\.\d+)?deg$/)) return parts[i]
    }
    return value
  }

  function flatColor(value, fallback) {
    var token = firstColorToken(value)
    var role = String(token || "").replace(/^\s+|\s+$/g, "").toLowerCase()
    if (role === "foreground" || role === "text") return root.foreground
    if (role === "accent") return root.accent
    if (role === "urgent") return root.urgent
    if (role === "muted") return root.muted
    if (role === "background") return root.background
    if (role === "transparent") return Qt.rgba(0, 0, 0, 0)

    var color = Geometry.canonicalColor(token, 1)
    if (typeof color === "string" && color === token && token.charAt(0) !== "#") return fallback
    return color
  }

  function composed(colorKey, alphaKey, colorFallback, alphaFallback) {
    return Util.alpha(flatColor(pick(colorKey, colorFallback), colorFallback), pickAlpha(alphaKey, alphaFallback))
  }

  readonly property QtObject bar: QtObject {
    property color background: root.background
    property color text: root.foreground
    property color active: root.accent
  }
  readonly property QtObject popups: QtObject {
    property color background: root.composed("popups.background", "popups.background-alpha", root.background, 0.98)
    property color text: root.foreground
    property color border: root.composed("popups.border", "popups.border-alpha", root.accent, 0.32)
  }
  readonly property QtObject tooltip: QtObject {
    property color background: root.background
    property color text: root.foreground
    property color border: Util.alpha(root.foreground, 0.35)
  }
}
