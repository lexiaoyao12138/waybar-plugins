import QtQuick
import qs.Commons

// One cached texture for every panel. Resizing stretches only the straight
// edges, avoiding a Canvas blur and texture upload on every animation frame.
Item {
  id: root
  property real radius: Style.windowCornerRadius

  BorderImage {
    x: -Style.popupShadowExtent
    y: -Style.popupShadowTop
    width: root.width + Style.popupShadowExtent * 2
    height: root.height + Style.popupShadowTop + Style.popupShadowBottom
    source: "popup-shadow.png"
    border.left: Style.popupShadowExtent + Style.windowCornerRadius
    border.right: Style.popupShadowExtent + Style.windowCornerRadius
    border.top: Style.popupShadowTop + Style.windowCornerRadius
    border.bottom: Style.popupShadowBottom + Style.windowCornerRadius
  }
}
