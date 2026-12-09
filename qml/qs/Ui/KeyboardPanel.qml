import QtQuick
import qs.Commons
import qs.Commons as Commons

Item {
  id: root

  anchors.fill: parent

  property var anchorItem: null
  property QtObject bar: null
  property var owner: null
  property int margin: Style.gapsOut
  property int padding: Style.spacing.popupPadding
  property int contentWidth: Style.space(380)
  property int contentHeight: Style.space(200)
  property bool centerOnBar: false
  property bool open: false
  property int gap: Style.gapsOut
  property Item focusTarget: null
  property Component content: null
  property bool contentRequested: false
  property var borderSpec: Border.surfaceSpec("popups", "border", Commons.Color.popups.border, Math.max(1, Style.space(1)))

  readonly property Item loadedContent: contentLoader.item
  readonly property real loadedContentHeight: contentLoader.item ? contentLoader.item.implicitHeight : 0

  property real drawnHeight: contentHeight
  property bool heightLive: false
  property rect morphFrom: Qt.rect(0, 0, 0, 0)
  property real morph: 1
  property bool popoutSwitching: false

  Behavior on drawnHeight {
    enabled: root.heightLive && root.morph >= 1
    NumberAnimation {
      duration: Style.duration(200)
      easing.type: Easing.Bezier
      easing.bezierCurve: Style.easeOut
    }
  }

  Timer {
    id: heightSettle
    interval: 60
    onTriggered: root.heightLive = root.open
  }

  function ensureContent() {
    if (content) contentRequested = true
    return contentLoader.item
  }

  function close() {
    if (owner && "close" in owner) owner.close()
    else if (typeof ShellBridge !== "undefined" && ShellBridge) ShellBridge.closePanel()
  }

  readonly property real screenW: width > 0 ? width : 1920
  readonly property real screenH: height > 0 ? height : 1044
  readonly property real availableCardWidth: Math.max(120, screenW - margin * 2)
  readonly property real availableCardHeight: Math.max(120, screenH - gap - margin)
  readonly property real verticalContentInset: padding * 2 + Border.top(borderSpec) + Border.bottom(borderSpec)

  function fittedContentWidth(w, cap) {
    var desired = Math.max(1, Number(w) || 1)
    var maxWidth = root.availableCardWidth > 0 ? root.availableCardWidth : desired
    if (cap !== undefined && Number(cap) > 0) maxWidth = Math.min(maxWidth, Number(cap))
    return Math.round(Math.min(desired, maxWidth))
  }

  function fittedContentHeight(implicitH, cap) {
    var desired = Math.max(root.verticalContentInset, (Number(implicitH) || 0) + root.verticalContentInset)
    var maxHeight = root.availableCardHeight > 0 ? root.availableCardHeight : desired
    if (cap !== undefined && Number(cap) > 0) maxHeight = Math.min(maxHeight, Number(cap))
    return Math.round(Math.min(desired, maxHeight))
  }

  readonly property point cardOrigin: {
    var x = centerOnBar
      ? (screenW - contentWidth) / 2
      : (screenW - contentWidth - margin)
    var y = gap
    x = Math.max(margin, Math.min(x, screenW - contentWidth - margin))
    y = Math.max(margin, Math.min(y, screenH - drawnHeight - margin))
    return Qt.point(Math.round(x), Math.round(y))
  }

  readonly property point growOrigin: Qt.point(
    centerOnBar ? Math.round(contentWidth / 2) : Math.round(contentWidth * 0.85),
    0
  )

  visible: open || card.opacity > 0
  z: open ? 10 : 1

  onOpenChanged: {
    heightLive = false
    if (open) {
      heightSettle.restart()
      if (content) contentRequested = true
      var prev = (typeof ShellBridge !== "undefined" && ShellBridge) ? ShellBridge.lastCardRect : ({})
      if (prev && prev.width > 0 && prev.height > 0 && prev.fromSwitch) {
        morphFrom = Qt.rect(prev.x, prev.y, prev.width, prev.height)
        popoutSwitching = true
        morphRun.restart()
      } else {
        morph = 1
        popoutSwitching = false
      }
      Qt.callLater(function() {
        if (root.open && root.focusTarget) root.focusTarget.forceActiveFocus()
        publishCardRect(false)
      })
    } else {
      if (typeof ShellBridge !== "undefined" && ShellBridge && ShellBridge.activePanel !== "") {
        publishCardRect(true)
      } else if (typeof ShellBridge !== "undefined" && ShellBridge) {
        ShellBridge.lastCardRect = ({})
      }
    }
  }

  onCardOriginChanged: if (open) publishCardRect(false)
  onContentWidthChanged: if (open) publishCardRect(false)
  onDrawnHeightChanged: if (open) publishCardRect(false)

  function publishCardRect(fromSwitch) {
    if (typeof ShellBridge === "undefined" || !ShellBridge) return
    ShellBridge.lastCardRect = {
      x: cardOrigin.x,
      y: cardOrigin.y,
      width: contentWidth,
      height: drawnHeight,
      fromSwitch: !!fromSwitch
    }
  }

  NumberAnimation {
    id: morphRun
    target: root
    property: "morph"
    from: 0
    to: 1
    duration: Style.duration(200)
    easing.type: Easing.Bezier
    easing.bezierCurve: Style.easeOut
    onFinished: root.popoutSwitching = false
  }

  function morphed(from, to) {
    return morph >= 1 ? to : from + (to - from) * morph
  }

  MouseArea {
    id: dismissArea
    anchors.fill: parent
    enabled: root.open
    acceptedButtons: Qt.AllButtons
    onPressed: root.close()
  }

  PopupShadow {
    x: card.x
    y: card.y
    width: card.width
    height: card.height
    opacity: card.opacity
    visible: root.visible
    radius: card.radius
    transform: Scale {
      origin.x: root.growOrigin.x
      origin.y: root.growOrigin.y
      xScale: 0.97 + 0.03 * card.shown
      yScale: 0.97 + 0.03 * card.shown
    }
  }

  BorderSurface {
    id: card
    x: root.morphed(root.morphFrom.x, root.cardOrigin.x)
    y: root.morphed(root.morphFrom.y, root.cardOrigin.y)
    width: root.morphed(root.morphFrom.width, root.contentWidth)
    height: root.morphed(root.morphFrom.height, root.drawnHeight)
    clip: root.morph < 1 || root.drawnHeight < root.contentHeight - 0.5
    color: "transparent"
    surfaceColor: Commons.Color.popups.background
    continuousCorners: true
    borderSpec: root.borderSpec
    padding: root.padding
    radius: Style.windowCornerRadius

    property real shown: root.open ? 1 : 0
    Behavior on shown {
      enabled: !root.popoutSwitching
      NumberAnimation {
        duration: Style.duration(showing.targetValue > 0 ? 170 : 120)
        easing.type: Easing.Bezier
        easing.bezierCurve: Style.easeOut
      }
      id: showing
    }
    opacity: shown
    transform: Scale {
      origin.x: root.growOrigin.x
      origin.y: root.growOrigin.y
      xScale: 0.97 + 0.03 * card.shown
      yScale: 0.97 + 0.03 * card.shown
    }

    MouseArea {
      anchors.fill: parent
      acceptedButtons: Qt.AllButtons
    }

    Item {
      id: contentHolder
      anchors.top: parent.top
      anchors.left: parent.left
      width: root.contentWidth - card.contentLeftInset - card.contentRightInset
      height: root.contentHeight - card.contentTopInset - card.contentBottomInset
      LayoutMirroring.enabled: Commons.I18n.rightToLeft
      LayoutMirroring.childrenInherit: true
      anchors.topMargin: card.contentTopInset
      anchors.leftMargin: card.contentLeftInset
      opacity: Math.min(1, root.morph * 1.6)

      Loader {
        id: contentLoader
        anchors.fill: parent
        focus: true
        active: !!root.content && (root.open || root.contentRequested)
        sourceComponent: root.content
        onLoaded: if (root.open && root.focusTarget) Qt.callLater(function() {
          if (root.open && root.focusTarget) root.focusTarget.forceActiveFocus()
        })
      }
    }
  }
}
