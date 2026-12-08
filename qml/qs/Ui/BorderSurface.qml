import QtQuick
import QtQuick.Shapes
import "../Commons/BorderGeometry.js" as Geometry
import qs.Commons

// Rectangle-compatible surface with Omarchy border specs. Uses native
// Rectangle.border for cheap flat/uniform borders and BorderOverlay for
// gradients or per-side widths.
Rectangle {
  id: root

  property bool continuousCorners: false
  property color surfaceColor: "transparent"
  property var borderSpec: Border.none()
  property real padding: 0
  property real topPadding: padding
  property real rightPadding: padding
  property real bottomPadding: padding
  property real leftPadding: padding

  readonly property real borderTop: Border.top(borderSpec)
  readonly property real borderRight: Border.right(borderSpec)
  readonly property real borderBottom: Border.bottom(borderSpec)
  readonly property real borderLeft: Border.left(borderSpec)
  readonly property real contentTopInset: borderTop + topPadding
  readonly property real contentRightInset: borderRight + rightPadding
  readonly property real contentBottomInset: borderBottom + bottomPadding
  readonly property real contentLeftInset: borderLeft + leftPadding
  readonly property bool usesOverlayBorder: Border.needsOverlay(borderSpec) || (continuousCorners && Geometry.maxWidth(borderSpec.widths) > 0)

  border.color: !continuousCorners && Border.canUseNative(borderSpec) ? Border.color(borderSpec) : "transparent"
  border.width: !continuousCorners && Border.canUseNative(borderSpec) ? Border.uniformWidth(borderSpec) : 0

  // The native Rectangle stays transparent for continuous surfaces. Both fill
  // and border use the same outline; controls retain their native renderer.
  Loader {
    anchors.fill: parent
    active: root.continuousCorners
    sourceComponent: Shape {
      anchors.fill: parent
      preferredRendererType: Shape.CurveRenderer
      ShapePath {
        strokeWidth: 0
        fillColor: root.surfaceColor
        PathSvg {
          path: Geometry.roundedRectPath(0, 0, root.width, root.height, {
            tlrx: root.radius, tlry: root.radius, trrx: root.radius, trry: root.radius,
            brrx: root.radius, brry: root.radius, blrx: root.radius, blry: root.radius
          }, true)
        }
      }
    }
  }

  Loader {
    anchors.fill: parent
    active: root.usesOverlayBorder

    sourceComponent: BorderOverlay {
      anchors.fill: parent
      radius: root.radius
      continuousCorners: root.continuousCorners
      borderSpec: root.borderSpec
    }
  }
}
