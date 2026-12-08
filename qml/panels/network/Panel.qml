import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import qs.Ui
import qs.Commons
import qs.Commons as Commons
import "Model.js" as Model

Panel {
  id: root
  moduleName: "omarchy.network"
  panelId: "network"

  readonly property var backend: (typeof NetworkBackend !== "undefined" && NetworkBackend) ? NetworkBackend : null
  readonly property bool networkManagerAvailable: backend ? backend.networkManagerAvailable : false
  readonly property bool wifiStationAvailable: backend ? backend.wifiStationAvailable : false
  readonly property bool wifiEnabled: backend ? backend.wifiEnabled : false
  readonly property string kind: backend ? backend.kind : "disconnected"
  readonly property string connectivity: backend ? backend.connectivity : "unknown"
  readonly property bool hasCaptivePortal: backend ? backend.hasCaptivePortal : false
  readonly property bool restricted: backend ? backend.restricted : false
  readonly property string icon: backend ? backend.icon : "󰤮"
  readonly property string connectedSsid: backend ? backend.connectedSsid : ""
  readonly property var info: backend ? backend.info : ({})
  readonly property bool hasTransferStats: backend ? backend.hasTransferStats : false
  readonly property real downloadRate: backend ? backend.downloadRate : 0
  readonly property real uploadRate: backend ? backend.uploadRate : 0
  readonly property bool hasInternetPing: backend ? backend.hasInternetPing : false
  readonly property real internetPingLatency: backend ? backend.internetPingLatency : -1
  readonly property int internetPingPacketLoss: backend ? backend.internetPingPacketLoss : 0
  readonly property var wifiNetworks: backend ? backend.wifiNetworks : []
  readonly property bool scanning: backend ? backend.scanning : false
  readonly property string actionSsid: backend ? backend.actionSsid : ""
  readonly property string actionKind: backend ? backend.actionKind : ""
  readonly property string failureSsid: backend ? backend.failureSsid : ""
  readonly property string failureReason: backend ? backend.failureReason : ""
  readonly property string passwordSsid: backend ? backend.passwordSsid : ""
  readonly property bool busy: backend ? backend.busy : false

  readonly property bool canToggleWifi: networkManagerAvailable && wifiStationAvailable
  readonly property string toggleHint: wifiEnabled ? Commons.I18n.t("network.turnWifiOff") : Commons.I18n.t("network.turnWifiOn")

  property string passwordText: ""
  property string identityText: ""

  property int connectionPhraseIndex: 0
  readonly property var connectionPhrases: [
    Commons.I18n.t("network.phrase1"),
    Commons.I18n.t("network.phrase2"),
    Commons.I18n.t("network.phrase3"),
    Commons.I18n.t("network.phrase4"),
    Commons.I18n.t("network.phrase5"),
    Commons.I18n.t("network.phrase6"),
    Commons.I18n.t("network.phrase7")
  ]
  readonly property string connectionPhrase: connectionPhrases[connectionPhraseIndex % connectionPhrases.length]

  // Keyboard focus: "header" | "portal" | "wifi"
  property string focusSection: "wifi"
  property int selectedIndex: -1
  property bool wifiActionFocused: false
  property bool cursorActive: false

  readonly property color hoverFill: bar ? Style.hoverFillFor(bar.foreground, Commons.Color.accent) : "transparent"
  readonly property color selectedFill: bar ? Style.selectedFillFor(bar.foreground, Commons.Color.accent) : "transparent"

  onOpenedChanged: {
    if (opened) {
      selectedIndex = wifiNetworks.length > 0 ? 0 : -1
      wifiActionFocused = false
      focusSection = hasCaptivePortal ? "portal" : (wifiNetworks.length > 0 ? "wifi" : (canToggleWifi ? "header" : "wifi"))
      cursorActive = hasCaptivePortal
    } else {
      passwordText = ""
      identityText = ""
    }
  }

  onPasswordSsidChanged: {
    if (passwordSsid === "" && opened) {
      passwordText = ""
      identityText = ""
      Qt.callLater(function() { if (panel.loadedContent) panel.loadedContent.forceActiveFocus() })
    }
  }

  onWifiNetworksChanged: {
    if (wifiNetworks.length === 0) {
      selectedIndex = -1
      wifiActionFocused = false
      if (focusSection === "wifi" && canToggleWifi) focusSection = "header"
    } else if (passwordSsid !== "") {
      for (var i = 0; i < wifiNetworks.length; i++) {
        if (wifiNetworks[i] && wifiNetworks[i].ssid === passwordSsid) {
          selectedIndex = i
          focusSection = "wifi"
          break
        }
      }
    } else if (selectedIndex >= wifiNetworks.length) {
      selectedIndex = wifiNetworks.length - 1
    } else if (selectedIndex < 0 && opened) {
      selectedIndex = 0
    }
    if (selectedIndex < 0 || selectedIndex >= wifiNetworks.length || !wifiNetworks[selectedIndex].canForget) {
      wifiActionFocused = false
    }
  }

  onHasCaptivePortalChanged: {
    if (hasCaptivePortal && opened && passwordSsid === "") {
      focusSection = "portal"
      cursorActive = true
    } else if (!hasCaptivePortal && focusSection === "portal") {
      focusSection = wifiNetworks.length > 0 ? "wifi" : (canToggleWifi ? "header" : "wifi")
    }
  }

  function headerDetail() {
    return Model.headerDetail(info, Commons.I18n.formatNumber)
  }

  function formatBytes(bytes) {
    return Model.formatBytes(bytes, Commons.I18n.formatNumber)
  }

  function formatRate(bytesPerSec) {
    return Model.formatRate(bytesPerSec, Commons.I18n.formatNumber)
  }

  function formatPingLatency(ms) {
    return Model.formatPingLatency(ms, hasInternetPing, Commons.I18n.t, Commons.I18n.formatNumber)
  }

  function formatPacketLoss(percent) {
    return Model.formatPacketLoss(percent, hasInternetPing, Commons.I18n.formatNumber)
  }

  function wifiSectionTitle(index) {
    return Model.wifiSectionTitle(wifiNetworks, index, Commons.I18n.t)
  }

  function copyToClipboard(value) {
    if (!value || typeof ShellBridge === "undefined" || !ShellBridge) return
    ShellBridge.copyToClipboard(value)
  }

  function selectByDelta(delta) {
    if (wifiNetworks.length === 0) { selectedIndex = -1; return }
    if (selectedIndex < 0) selectedIndex = delta > 0 ? 0 : wifiNetworks.length - 1
    else selectedIndex = Math.max(0, Math.min(wifiNetworks.length - 1, selectedIndex + delta))
    wifiActionFocused = false
  }

  function selectWifiActionByDelta(delta) {
    if (selectedIndex < 0 || selectedIndex >= wifiNetworks.length) return
    if (!wifiNetworks[selectedIndex].canForget) {
      wifiActionFocused = false
      return
    }
    if (delta > 0) wifiActionFocused = true
    else if (delta < 0) wifiActionFocused = false
  }

  function activateSelected() {
    if (!backend || busy || selectedIndex < 0 || selectedIndex >= wifiNetworks.length) return
    var net = wifiNetworks[selectedIndex]
    if (!net) return
    if (wifiActionFocused && net.canForget) { backend.forgetNetwork(net.ssid); return }
    if (net.connected) { backend.disconnectWifi(); return }
    if (net.requiresCredentials && !net.known) {
      passwordText = ""
      identityText = ""
      backend.openPasswordPrompt(net.ssid)
      return
    }
    backend.connectKnownOrOpen(net.ssid)
  }

  Timer {
    id: connectionPhraseTimer
    interval: 2800
    running: root.opened && !root.restricted && (root.info.type === "ethernet" || root.kind === "wifi")
    repeat: true
    onTriggered: connectionPhraseSwap.restart()
  }

  SequentialAnimation {
    id: connectionPhraseSwap
    PropertyAnimation {
      target: panel.loadedContent ? panel.loadedContent.heroMeta : null; property: "opacity"
      to: 0.0; duration: Style.duration(150); easing.type: Easing.OutCubic
    }
    ScriptAction {
      script: root.connectionPhraseIndex = (root.connectionPhraseIndex + 1) % root.connectionPhrases.length
    }
    PropertyAnimation {
      target: panel.loadedContent ? panel.loadedContent.heroMeta : null; property: "opacity"
      to: 1.0; duration: Style.duration(200); easing.type: Easing.OutCubic
    }
  }

  KeyboardPanel {
    id: panel
    owner: root
    bar: root.bar
    open: root.opened
    centerOnBar: false
    focusTarget: panel.loadedContent
    contentWidth: panel.fittedContentWidth(Style.space(380))
    contentHeight: panel.fittedContentHeight(panel.loadedContentHeight)

    content: PanelKeyCatcher {
      id: keyCatcher
      property alias heroMeta: heroMeta
      implicitHeight: column.implicitHeight
      anchors.fill: parent
      blocked: root.passwordSsid !== ""

      onMoveRequested: function(dx, dy) {
        if (!root.cursorActive) {
          root.cursorActive = true
          if (dy >= 0) return
        }
        if (dy !== 0) {
          if (root.focusSection === "header") {
            if (dy > 0) {
              if (root.hasCaptivePortal) root.focusSection = "portal"
              else if (root.wifiNetworks.length > 0) { root.focusSection = "wifi"; root.selectedIndex = 0 }
            }
          } else if (root.focusSection === "portal") {
            if (dy < 0 && root.canToggleWifi) root.focusSection = "header"
            else if (dy > 0 && root.wifiNetworks.length > 0) { root.focusSection = "wifi"; root.selectedIndex = 0 }
          } else {
            if (dy < 0 && root.selectedIndex <= 0) {
              if (root.hasCaptivePortal) root.focusSection = "portal"
              else if (root.canToggleWifi) root.focusSection = "header"
              root.wifiActionFocused = false
            } else {
              root.selectByDelta(dy)
            }
          }
        }
        if (dx !== 0 && root.focusSection === "wifi") {
          root.selectWifiActionByDelta(dx)
        }
      }

      onActivateRequested: {
        if (!root.cursorActive) return
        if (root.focusSection === "header" && root.canToggleWifi && root.backend) root.backend.toggleWifi()
        else if (root.focusSection === "portal" && root.backend) root.backend.openCaptivePortal()
        else if (root.focusSection === "wifi") root.activateSelected()
      }
      onCloseRequested: root.close()
      onTabRequested: function(direction) { root.switchPanel(direction) }
      onTextKey: function(t) {
        if (!root.backend) return
        if (t === "r" || t === "R") root.backend.refresh(true)
        else if (t === "w" || t === "W") root.backend.toggleWifi()
      }

      Column {
        id: column
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        spacing: Style.space(12)

        // Hero
        Item {
          width: parent.width
          implicitHeight: Math.max(heroIcon.implicitHeight, heroLabels.implicitHeight, heroActions.implicitHeight)

          Text {
            id: heroIcon
            textFormat: Text.PlainText
            text: root.icon
            color: root.restricted ? root.bar.urgent : root.bar.foreground
            font.family: root.bar.fontFamily
            font.pixelSize: Style.font.display
            opacity: root.networkManagerAvailable ? 1.0 : 0.5
            anchors.left: parent.left
            anchors.verticalCenter: parent.verticalCenter
          }

          RowLayout {
            id: heroActions
            spacing: Style.space(8)
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter

            ToggleSwitch {
              id: powerSwitch
              visible: root.canToggleWifi
              checked: root.wifiEnabled
              hasCursor: root.cursorActive && root.focusSection === "header"
              foreground: root.bar.foreground
              Layout.alignment: Qt.AlignVCenter
              onHovered: function(on) { if (on) { root.cursorActive = true; root.focusSection = "header" } }
              onToggled: if (root.backend) root.backend.toggleWifi()

              PanelToolTip {
                visible: powerSwitch.containsMouse
                text: root.toggleHint
                fontFamily: root.bar.fontFamily
              }
            }
          }

          Column {
            id: heroLabels
            anchors.left: heroIcon.right
            anchors.leftMargin: Style.space(14)
            anchors.right: parent.right
            anchors.rightMargin: heroActions.width > 0 ? heroActions.width + Style.space(12) : 0
            anchors.verticalCenter: parent.verticalCenter
            spacing: Style.space(2)

            Text {
              id: heroSsid
              textFormat: Text.PlainText
              width: parent.width
              readonly property string title: {
                if (root.kind === "wifi") return root.connectedSsid || root.info.ssid || "Wi-Fi"
                if (root.kind === "ethernet" || root.info.type === "ethernet") return Commons.I18n.t("network.ethernet")
                return root.info.iface || Commons.I18n.t("network.disconnected")
              }
              readonly property string detail: root.headerDetail()
              text: detail !== "" ? title + " (" + detail + ")" : title
              color: root.bar.foreground
              font.family: root.bar.fontFamily
              font.pixelSize: Style.font.title
              font.bold: true
              elide: Text.ElideRight
            }

            Text {
              id: heroMeta
              textFormat: Text.PlainText
              width: parent.width
              text: {
                if (root.hasCaptivePortal) return ""
                if (root.restricted) return Commons.I18n.t("network.limitedAccessHeader")
                if (root.kind === "wifi" || root.kind === "ethernet" || root.info.type === "ethernet") {
                  return root.connectionPhrase.toUpperCase()
                }
                return Commons.I18n.t("network.notConnected")
              }
              visible: text !== ""
              color: root.restricted ? root.bar.urgent : Qt.darker(root.bar.foreground, 1.4)
              font.family: root.bar.fontFamily
              font.pixelSize: Style.font.caption
              font.bold: true
              font.letterSpacing: 1.2
              elide: Text.ElideRight
            }
          }
        }

        Button {
          id: portalAction
          visible: root.hasCaptivePortal
          width: parent.width
          text: Commons.I18n.t("network.openCaptivePortal")
          iconText: "󰏌"
          foreground: root.bar.urgent
          accent: root.bar.urgent
          fontFamily: root.bar.fontFamily
          verticalPadding: Style.space(10)
          bordered: true
          active: true
          hasCursor: root.cursorActive && root.focusSection === "portal"
          onHovered: function(on) {
            if (!on) return
            root.cursorActive = true
            root.focusSection = "portal"
          }
          onClicked: if (root.backend) root.backend.openCaptivePortal()
        }

        // 2x4 connection details grid
        Column {
          visible: !!root.info.iface
          width: parent.width
          spacing: Style.spacing.labelGap

          GridLayout {
            width: parent.width
            columns: 4
            columnSpacing: Style.space(16)
            rowSpacing: Style.spacing.labelGap

            InfoLabel { text: Commons.I18n.t("network.ping") }
            DetailValue {
              text: root.formatPingLatency(root.internetPingLatency)
              color: root.hasInternetPing && root.internetPingPacketLoss > 0 ? root.bar.urgent : root.bar.foreground
            }
            InfoLabel { text: Commons.I18n.t("network.packetLoss") }
            DetailValue {
              text: root.formatPacketLoss(root.internetPingPacketLoss)
              color: root.hasInternetPing && root.internetPingPacketLoss > 0 ? root.bar.urgent : root.bar.foreground
            }

            InfoLabel { text: Commons.I18n.t("network.receiving") }
            DetailValue { text: root.hasTransferStats ? root.formatRate(root.downloadRate) : "--" }
            InfoLabel { text: Commons.I18n.t("network.sending") }
            DetailValue { text: root.hasTransferStats ? root.formatRate(root.uploadRate) : "--" }

            InfoLabel { text: Commons.I18n.t("network.downloaded") }
            DetailValue { text: root.hasTransferStats ? root.formatBytes(parseFloat(root.info.rx_bytes || "0")) : "--" }
            InfoLabel { text: Commons.I18n.t("network.uploaded") }
            DetailValue { text: root.hasTransferStats ? root.formatBytes(parseFloat(root.info.tx_bytes || "0")) : "--" }

            InfoLabel { text: Commons.I18n.t("network.ipAddress") }
            DetailValue {
              text: root.info.ip || "--"
              copyable: !!root.info.ip
              tooltipText: Commons.I18n.t("network.copyIp")
            }
            InfoLabel { text: Commons.I18n.t("network.gateway") }
            DetailValue {
              text: root.info.gateway || "--"
              copyable: !!root.info.gateway
              tooltipText: Commons.I18n.t("network.copyGateway")
            }
          }
        }

        // Wi-Fi list (only when a Wi-Fi device is present)
        PanelSeparator {
          visible: root.wifiStationAvailable
          foreground: root.bar.foreground
        }

        PanelSectionHeader {
          visible: root.wifiStationAvailable && root.scanning
          text: Commons.I18n.t("network.scanningWifi")
          foreground: root.bar.foreground
          fontFamily: root.bar.fontFamily
        }

        ListView {
          id: networkList
          visible: root.wifiStationAvailable
          width: parent.width
          height: Math.min(contentHeight, Style.space(240))
          spacing: Style.space(4)
          clip: true
          boundsBehavior: Flickable.StopAtBounds
          interactive: contentHeight > height

          ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }

          model: root.wifiStationAvailable ? root.wifiNetworks : []
          currentIndex: root.selectedIndex
          onCurrentIndexChanged: if (currentIndex >= 0) positionViewAtIndex(currentIndex, ListView.Contain)

          delegate: Item {
            required property var modelData
            required property int index
            readonly property string sectionTitle: root.wifiSectionTitle(index)
            width: ListView.view.width
            height: delegateColumn.implicitHeight

            Column {
              id: delegateColumn
              width: parent.width
              spacing: Style.space(4)

              PanelSectionHeader {
                visible: sectionTitle !== ""
                text: sectionTitle
                foreground: root.bar.foreground
                fontFamily: root.bar.fontFamily
                height: visible ? implicitHeight : 0
              }

              NetworkRow {
                id: row
                width: parent.width
                net: modelData
                index: parent.parent.index
              }
            }
          }
        }
      }
    }
  }

  component NetworkRow: CursorSurface {
    id: row
    required property var net
    required property int index

    readonly property bool isConnected: !!(net && net.connected)
    readonly property bool isKnown: !!(net && net.known)
    readonly property bool requiresCredentials: !!(net && net.requiresCredentials)
    readonly property bool isEnterprise: !!(net && net.enterprise)
    readonly property bool canForget: !!(net && net.canForget)
    readonly property bool isSelected: root.focusSection === "wifi" && root.selectedIndex === index
    readonly property bool forgetFocused: isSelected && root.wifiActionFocused && canForget
    readonly property bool forgetVisible: canForget && (!requiresCredentials || forgetFocused || rightMouse.containsMouse)

    hasCursor: root.cursorActive && isSelected && !root.wifiActionFocused
    current: isConnected
    foreground: root.bar.foreground
    fill: root.hoverFill
    currentFill: root.selectedFill

    readonly property bool isBusy: root.actionKind !== "" && root.actionSsid === (net ? net.ssid : "")
    readonly property bool isFailed: root.failureReason !== "" && root.failureSsid === (net ? net.ssid : "")
    readonly property bool isPasswordOpen: root.passwordSsid !== "" && root.passwordSsid === (net ? net.ssid : "")

    function submitCredentials() {
      if (!root.backend || !net || root.busy || root.passwordText.length === 0) return
      if (!isEnterprise) {
        root.backend.connectWithPassphrase(net.ssid, root.passwordText)
      } else if (root.identityText.length > 0) {
        root.backend.connectEnterprise(net.ssid, root.identityText, root.passwordText)
      }
    }

    readonly property string statusText: {
      if (!net) return ""
      if (isPasswordOpen) return ""
      if (isBusy && root.actionKind === "connect") return Commons.I18n.t("network.connecting")
      if (isBusy && root.actionKind === "disconnect") return Commons.I18n.t("network.disconnecting")
      if (isBusy && root.actionKind === "forget") return Commons.I18n.t("network.forgetting")
      if (isFailed) return root.failureReason || Commons.I18n.t("network.failed")
      if (isConnected && root.kind === "wifi" && root.hasCaptivePortal) return Commons.I18n.t("network.signInRequired")
      if (isConnected) return Commons.I18n.t("network.connected")
      return ""
    }

    readonly property color statusColor: {
      if (isFailed) return root.bar.urgent
      if (isBusy) return root.bar.foreground
      if (isConnected && root.kind === "wifi" && root.hasCaptivePortal) return root.bar.urgent
      if (isConnected) return root.bar.foreground
      return Qt.darker(root.bar.foreground, 1.5)
    }

    implicitHeight: rowBody.implicitHeight + (isPasswordOpen ? passwordPanel.implicitHeight + Style.spacing.md : 0)

    MouseArea {
      id: rowMouse
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.top: parent.top
      height: rowBody.implicitHeight
      hoverEnabled: true
      acceptedButtons: Qt.LeftButton
      cursorShape: Qt.PointingHandCursor
      enabled: !root.busy

      onContainsMouseChanged: if (containsMouse) {
        root.cursorActive = true
        root.focusSection = "wifi"
        root.selectedIndex = row.index
        root.wifiActionFocused = false
      }

      onClicked: {
        if (!row.net || !root.backend) return
        root.cursorActive = true
        root.focusSection = "wifi"
        root.selectedIndex = row.index
        root.wifiActionFocused = false
        if (row.isConnected) {
          root.backend.disconnectWifi()
          return
        }
        if (row.requiresCredentials && !row.isKnown) {
          root.passwordText = ""
          root.identityText = ""
          root.backend.openPasswordPrompt(row.net.ssid)
          return
        }
        root.backend.connectKnownOrOpen(row.net.ssid)
      }
    }

    Item {
      id: rowBody
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.top: parent.top
      anchors.leftMargin: Style.space(10)
      anchors.rightMargin: Style.space(10)
      implicitHeight: Math.max(networkIcon.implicitHeight, networkInfo.implicitHeight, rightAction.implicitHeight) + Style.spacing.rowPaddingX

      Text {
        id: networkIcon
        textFormat: Text.PlainText
        text: row.net ? Model.connectionIcon("wifi", row.net.signal,
          row.isConnected && root.kind === "wifi" ? root.connectivity : "") : ""
        color: row.statusColor
        font.family: root.bar.fontFamily
        font.pixelSize: Style.font.title
        anchors.left: parent.left
        anchors.verticalCenter: parent.verticalCenter
      }

      Item {
        id: rightAction
        visible: row.requiresCredentials || row.canForget
        width: Style.space(22)
        implicitHeight: lockIndicator.implicitHeight
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter

        Text {
          id: lockIndicator
          textFormat: Text.PlainText
          visible: row.requiresCredentials || row.forgetVisible
          width: parent.width
          anchors.verticalCenter: parent.verticalCenter
          horizontalAlignment: Text.AlignHCenter
          text: row.forgetVisible ? "󰅙" : "󰌾"
          color: row.forgetVisible ? root.bar.urgent : Qt.darker(root.bar.foreground, 1.4)
          font.family: root.bar.fontFamily
          font.pixelSize: Style.font.subtitle
        }

        BorderSurface {
          anchors.fill: parent
          visible: row.forgetFocused
          color: Style.hoverFillFor(root.bar.urgent, root.bar.urgent)
          borderSpec: Border.controlSpec("hover-cursor", root.bar.urgent, root.bar.urgent)
          radius: Style.cornerRadius
          z: -1
        }

        MouseArea {
          id: rightMouse
          anchors.fill: parent
          hoverEnabled: true
          acceptedButtons: Qt.LeftButton
          enabled: row.canForget && !root.busy
          cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
          onContainsMouseChanged: if (containsMouse) {
            root.cursorActive = true
            root.focusSection = "wifi"
            root.selectedIndex = row.index
            root.wifiActionFocused = true
          }
          onClicked: if (row.net && root.backend) root.backend.forgetNetwork(row.net.ssid)
        }

        PanelToolTip {
          visible: rightMouse.containsMouse || row.forgetFocused
          text: Commons.I18n.t("network.forgetNetwork")
          fontFamily: root.bar.fontFamily
        }
      }

      Column {
        id: networkInfo
        spacing: Style.space(1)
        anchors.left: networkIcon.right
        anchors.leftMargin: Style.space(10)
        anchors.right: rightAction.visible ? rightAction.left : parent.right
        anchors.rightMargin: rightAction.visible ? Style.space(8) : 0
        anchors.verticalCenter: parent.verticalCenter

        Text {
          textFormat: Text.PlainText
          text: row.net ? (row.net.ssid || Commons.I18n.t("network.hidden")) : ""
          color: root.bar.foreground
          font.family: root.bar.fontFamily
          font.pixelSize: Style.font.body
          elide: Text.ElideRight
          width: parent.width
        }
        Text {
          textFormat: Text.PlainText
          text: row.statusText
          visible: row.statusText !== ""
          height: visible ? implicitHeight : 0
          color: row.statusColor
          font.family: root.bar.fontFamily
          font.pixelSize: Style.font.caption
          elide: Text.ElideRight
          width: parent.width
        }
      }
    }

    Item {
      id: passwordPanel
      visible: row.isPasswordOpen
      anchors.left: parent.left
      anchors.right: parent.right
      anchors.top: rowMouse.bottom
      anchors.leftMargin: Style.space(10)
      anchors.rightMargin: Style.space(10)
      anchors.topMargin: Style.space(4)
      implicitHeight: (idField.visible ? idField.implicitHeight + Style.space(4) : 0) + pwField.implicitHeight + Style.spacing.rowGap
      height: implicitHeight

      TextField {
        id: idField
        visible: row.isEnterprise && !row.isBusy
        anchors.left: parent.left
        anchors.right: connectPwBtn.left
        anchors.top: parent.top
        anchors.rightMargin: Style.space(6)
        placeholderText: Commons.I18n.t("network.identity")
        font.family: Style.font.family
        font.pixelSize: Style.font.body
        foreground: root.bar.foreground
        horizontalPadding: Style.spacing.controlGap
        verticalPadding: Style.spacing.controlPaddingY
        enabled: !row.isBusy
        text: row.isPasswordOpen ? root.identityText : ""

        onAccepted: pwField.forceActiveFocus()
        onTextChanged: if (row.isPasswordOpen && text !== root.identityText) root.identityText = text
        Keys.onEscapePressed: if (root.backend) root.backend.cancelPasswordPrompt()

        onVisibleChanged: if (visible) Qt.callLater(forceActiveFocus)
      }

      TextField {
        id: pwField
        visible: !row.isBusy
        anchors.left: parent.left
        anchors.right: connectPwBtn.left
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Style.spacing.rowGap / 2
        anchors.rightMargin: Style.space(6)
        password: true
        placeholderText: Commons.I18n.t("network.passphrase")
        font.family: Style.font.family
        font.pixelSize: Style.font.body
        foreground: root.bar.foreground
        horizontalPadding: Style.spacing.controlGap
        verticalPadding: Style.spacing.controlPaddingY
        enabled: !row.isBusy
        text: row.isPasswordOpen ? root.passwordText : ""

        onAccepted: row.submitCredentials()
        onTextChanged: if (row.isPasswordOpen && text !== root.passwordText) root.passwordText = text
        Keys.onEscapePressed: if (root.backend) root.backend.cancelPasswordPrompt()

        onVisibleChanged: if (visible && !row.isEnterprise) Qt.callLater(forceActiveFocus)
      }

      BorderSurface {
        visible: row.isBusy
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        height: Style.spacing.controlHeight
        color: Style.normalFillFor(root.bar.foreground)
        borderSpec: Border.controlSpec("normal", root.bar.foreground, Commons.Color.accent)
        radius: Style.cornerRadius

        Text {
          textFormat: Text.PlainText
          anchors.fill: parent
          horizontalAlignment: Text.AlignHCenter
          verticalAlignment: Text.AlignVCenter
          text: Commons.I18n.t("network.connecting")
          color: root.bar.foreground
          font.family: root.bar.fontFamily
          font.pixelSize: Style.font.bodySmall
        }
      }

      PanelActionButton {
        id: connectPwBtn
        visible: !row.isBusy
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        enabled: row.net && pwField.text.length > 0 && (!row.isEnterprise || idField.text.length > 0)
        iconText: "󰄬"
        tooltipText: Commons.I18n.t("network.connect")
        foreground: root.bar.foreground
        fontFamily: root.bar.fontFamily
        onClicked: row.submitCredentials()
      }
    }
  }

  component DetailValue: InfoValue {
    property bool copyable: false
    property string tooltipText: Commons.I18n.t("network.copyToClipboard")

    Layout.fillWidth: true
    horizontalAlignment: Text.AlignRight

    MouseArea {
      id: valueMouse
      anchors.fill: parent
      enabled: copyable && parent.text !== "" && parent.text !== "--"
      hoverEnabled: enabled
      cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
      onClicked: root.copyToClipboard(parent.text)
    }

    PanelToolTip {
      visible: valueMouse.enabled && valueMouse.containsMouse
      text: tooltipText
      fontFamily: root.bar.fontFamily
    }
  }

  component InfoLabel: Text {
    textFormat: Text.PlainText
    color: root.bar.foreground
    opacity: 0.6
    font.family: root.bar.fontFamily
    font.pixelSize: Style.font.bodySmall
  }

  component InfoValue: Text {
    textFormat: Text.PlainText
    color: root.bar.foreground
    font.family: root.bar.fontFamily
    font.pixelSize: Style.font.bodySmall
  }
}
