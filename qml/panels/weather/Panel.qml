import QtQuick
import qs.Commons
import qs.Commons as Commons
import qs.Ui

Panel {
  id: root
  moduleName: "omarchy.weather"
  panelId: "weather"
  readonly property var backend: WeatherBackend
  readonly property color foreground: bar ? bar.foreground : Commons.Color.foreground
  readonly property string fontFamily: bar ? bar.fontFamily : Style.font.family
  property bool editingLocation: false
  property int selectedSuggestion: -1

  onOpenedChanged: {
    if (!opened) {
      editingLocation = false
      backend.cancelSearch()
    }
  }

  Connections {
    target: root.backend
    function onLocationCommitted() {
      root.editingLocation = false
      if (panel.loadedContent) panel.loadedContent.forceActiveFocus()
    }
    function onSuggestionsChanged() {
      root.selectedSuggestion = root.backend.suggestions.length > 0 ? 0 : -1
    }
  }

  function editLocation() {
    root.editingLocation = true
    Qt.callLater(function() {
      if (!panel.loadedContent) return
      var field = panel.loadedContent.locationField
      field.text = ""
      field.forceActiveFocus()
    })
  }

  KeyboardPanel {
    id: panel
    owner: root
    bar: root.bar
    open: root.opened
    centerOnBar: true
    focusTarget: panel.loadedContent
    contentWidth: panel.fittedContentWidth(Style.space(480))
    contentHeight: panel.fittedContentHeight(panel.loadedContentHeight)

    content: PanelKeyCatcher {
      id: keys
      anchors.fill: parent
      property alias locationField: locationField
      implicitHeight: weatherColumn.implicitHeight
      blocked: root.editingLocation
      onCloseRequested: root.close()
      onTabRequested: function(direction) { root.switchPanel(direction) }
      onTextKey: function(text) {
        if (text === "r" || text === "R") root.backend.refresh()
        if (text === "e" || text === "E") root.editLocation()
      }

      Flickable {
        anchors.fill: parent
        contentHeight: weatherColumn.implicitHeight
        contentWidth: width
        clip: true
        boundsBehavior: Flickable.StopAtBounds
        interactive: contentHeight > height

        Column {
          id: weatherColumn
          width: parent.width
          spacing: Style.space(18)

          Item {
            width: parent.width
            height: Math.max(hero.implicitHeight, stats.implicitHeight) + Style.space(16)

            Row {
              id: hero
              anchors.left: parent.left
              anchors.leftMargin: Style.space(12)
              anchors.verticalCenter: parent.verticalCenter
              spacing: Style.space(12)

              Text {
                anchors.verticalCenter: parent.verticalCenter
                text: root.backend.icon
                textFormat: Text.PlainText
                color: root.foreground
                font.family: root.fontFamily
                font.pixelSize: 64
              }

              Column {
                anchors.verticalCenter: parent.verticalCenter
                spacing: Style.space(2)
                Text {
                  objectName: "weatherTemperature"
                  text: root.backend.temperature
                  textFormat: Text.PlainText
                  color: root.foreground
                  font.family: root.fontFamily
                  font.pixelSize: 44
                  font.bold: true
                }
                Text {
                  text: root.backend.description
                  textFormat: Text.PlainText
                  color: Qt.darker(root.foreground, 1.4)
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.bodySmall
                }
              }
            }

            Column {
              id: stats
              anchors.right: parent.right
              anchors.rightMargin: Style.space(12)
              anchors.verticalCenter: parent.verticalCenter
              spacing: Style.space(7)

              Text {
                text: root.backend.location
                textFormat: Text.PlainText
                width: Style.space(150)
                elide: Text.ElideRight
                color: locationMouse.containsMouse ? Commons.Color.accent : root.foreground
                font.family: root.fontFamily
                font.pixelSize: Style.font.body
                font.bold: true
                MouseArea {
                  id: locationMouse
                  anchors.fill: parent
                  hoverEnabled: true
                  cursorShape: Qt.PointingHandCursor
                  onClicked: root.editLocation()
                }
                PanelToolTip { visible: locationMouse.containsMouse; text: "选择城市" }
              }

              Repeater {
                model: [
                  { label: "体感", value: root.backend.feelsLike },
                  { label: "风", value: root.backend.wind },
                  { label: "湿度", value: root.backend.humidity }
                ]
                Row {
                  required property var modelData
                  spacing: Style.space(10)
                  Text {
                    width: Style.space(30)
                    text: modelData.label
                    textFormat: Text.PlainText
                    color: Qt.darker(root.foreground, 1.5)
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.bodySmall
                  }
                  Text {
                    text: modelData.value
                    textFormat: Text.PlainText
                    color: root.foreground
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.bodySmall
                  }
                }
              }
            }
          }

          Column {
            width: parent.width
            spacing: Style.space(5)
            visible: root.editingLocation

            TextField {
              id: locationField
              objectName: "weatherLocationField"
              width: parent.width
              placeholderText: "搜索城市，支持中文、拼音或英文"
              onTextEdited: root.backend.search(text)
              onAccepted: {
                if (root.selectedSuggestion >= 0) root.backend.selectSuggestion(root.selectedSuggestion)
                else if (!root.backend.searching && text.trim() !== "") root.backend.setNamedLocation(text)
              }
              Keys.onPressed: function(event) {
                if (event.key === Qt.Key_Escape) {
                  root.editingLocation = false
                  root.backend.cancelSearch()
                  keys.forceActiveFocus()
                  event.accepted = true
                } else if (event.key === Qt.Key_Down) {
                  root.selectedSuggestion = Math.min(root.backend.suggestions.length - 1, root.selectedSuggestion + 1)
                  event.accepted = true
                } else if (event.key === Qt.Key_Up) {
                  root.selectedSuggestion = Math.max(0, root.selectedSuggestion - 1)
                  event.accepted = true
                }
              }
            }

            Text {
              visible: root.backend.searching || root.backend.searchError !== ""
              text: root.backend.searching ? "正在搜索…" : root.backend.searchError
              textFormat: Text.PlainText
              color: Qt.darker(root.foreground, 1.4)
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
            }

            Repeater {
              model: root.backend.suggestions
              Rectangle {
                required property var modelData
                required property int index
                width: weatherColumn.width
                height: suggestionText.implicitHeight + Style.space(14)
                radius: Style.cornerRadius
                color: suggestionMouse.containsMouse || root.selectedSuggestion === index
                  ? Style.hoverFillFor(root.foreground, Commons.Color.accent) : "transparent"
                Text {
                  id: suggestionText
                  anchors.verticalCenter: parent.verticalCenter
                  x: Style.space(8)
                  width: parent.width - Style.space(16)
                  text: modelData.name + " · " + modelData.description
                  textFormat: Text.PlainText
                  elide: Text.ElideRight
                  color: root.foreground
                  font.family: root.fontFamily
                  font.pixelSize: Style.font.body
                }
                MouseArea {
                  id: suggestionMouse
                  anchors.fill: parent
                  hoverEnabled: true
                  cursorShape: Qt.PointingHandCursor
                  onClicked: root.backend.selectSuggestion(index)
                }
              }
            }
          }

          Rectangle {
            visible: root.backend.forecastDays.length > 0
            width: parent.width
            height: Style.spacing.hairline
            color: root.foreground
            opacity: 0.12
          }

          Row {
            width: parent.width
            visible: root.backend.forecastDays.length > 0
            Repeater {
              model: root.backend.forecastDays
              Item {
                required property var modelData
                width: weatherColumn.width / Math.max(1, root.backend.forecastDays.length)
                height: forecast.implicitHeight
                Column {
                  id: forecast
                  anchors.horizontalCenter: parent.horizontalCenter
                  spacing: Style.space(6)
                  Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: modelData.day
                    textFormat: Text.PlainText
                    color: Qt.darker(root.foreground, 1.4)
                    font.family: root.fontFamily
                    font.pixelSize: Style.font.caption
                  }
                  Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: modelData.icon
                    textFormat: Text.PlainText
                    color: root.foreground
                    font.family: root.fontFamily
                    font.pixelSize: 28
                  }
                  Row {
                    spacing: Style.space(8)
                    Text {
                      text: modelData.maximum
                      textFormat: Text.PlainText
                      color: root.foreground
                      font.family: root.fontFamily
                      font.pixelSize: Style.font.body
                    }
                    Text {
                      text: modelData.minimum
                      textFormat: Text.PlainText
                      color: Qt.darker(root.foreground, 1.5)
                      font.family: root.fontFamily
                      font.pixelSize: Style.font.body
                    }
                  }
                }
              }
            }
          }

          Item {
            width: parent.width
            height: Math.max(statusText.implicitHeight, actions.implicitHeight)
            Text {
              id: statusText
              anchors.left: parent.left
              anchors.right: actions.left
              anchors.rightMargin: Style.space(8)
              anchors.verticalCenter: parent.verticalCenter
              text: root.backend.status
              textFormat: Text.PlainText
              wrapMode: Text.WordWrap
              color: Qt.darker(root.foreground, 1.5)
              font.family: root.fontFamily
              font.pixelSize: Style.font.caption
            }
            Row {
              id: actions
              anchors.right: parent.right
              spacing: Style.space(6)
              PanelActionButton {
                iconText: root.backend.imperial ? "°F" : "°C"
                tooltipText: "切换摄氏 / 华氏"
                foreground: root.foreground
                onClicked: root.backend.toggleUnit()
              }
              PanelActionButton {
                iconText: "󰍎"
                tooltipText: root.backend.autoLocation ? "重新自动定位" : "恢复自动定位"
                foreground: root.backend.autoLocation ? Commons.Color.accent : root.foreground
                onClicked: root.backend.useAutoLocation()
              }
              PanelActionButton {
                iconText: "󰑐"
                tooltipText: "刷新天气"
                foreground: root.foreground
                enabled: !root.backend.loading
                onClicked: root.backend.refresh()
              }
            }
          }
        }
      }
    }
  }
}
