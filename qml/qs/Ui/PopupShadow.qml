import QtQuick
import qs.Commons

// A separate, non-interactive shadow keeps translucent surfaces and their
// contents untouched. Canvas caches the result until the card size changes.
Item {
  id: root
  property real radius: Style.windowCornerRadius

  Canvas {
    id: canvas
    x: -Style.popupShadowExtent
    y: -Style.popupShadowTop
    width: root.width + Style.popupShadowExtent * 2
    height: root.height + Style.popupShadowTop + Style.popupShadowBottom
    renderTarget: Canvas.Image
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()
    Connections {
      target: root
      function onRadiusChanged() { canvas.requestPaint() }
    }

    onPaint: {
      var ctx = getContext("2d")
      ctx.reset()
      ctx.clearRect(0, 0, width, height)
      var x = Style.popupShadowExtent
      var y = Style.popupShadowTop
      var w = root.width
      var h = root.height
      if (w <= 0 || h <= 0) return
      var r = Math.max(0, Math.min(root.radius, w / 2, h / 2))
      ctx.beginPath()
      ctx.moveTo(x + r, y)
      // Same fourth-order superellipse and polar sampling as BorderSurface.
      var centers = [[x + w - r, y + r], [x + w - r, y + h - r],
                     [x + r, y + h - r], [x + r, y + r]]
      for (var corner = 0; corner < 4; ++corner) {
        for (var i = 0; i <= 64; ++i) {
          var angle = (corner - 1 + i / 64) * Math.PI / 2
          var dx = Math.cos(angle)
          var dy = Math.sin(angle)
          var norm = Math.pow(Math.pow(dx, 4) + Math.pow(dy, 4), 0.25)
          ctx.lineTo(centers[corner][0] + r * dx / norm,
                     centers[corner][1] + r * dy / norm)
        }
      }
      ctx.closePath()
      ctx.fillStyle = "black"
      ctx.shadowColor = Style.popupShadowColor.toString()
      ctx.shadowBlur = Style.popupShadowSoftness
      ctx.shadowOffsetY = Style.popupShadowOffsetY
      ctx.fill()
      // Desktop shadows are cut out underneath the window geometry, so the
      // panel's translucent fill retains its original color and opacity.
      ctx.shadowColor = "transparent"
      ctx.shadowBlur = 0
      ctx.shadowOffsetY = 0
      ctx.globalCompositeOperation = "destination-out"
      ctx.fill()
    }
  }
}
