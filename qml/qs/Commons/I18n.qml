pragma Singleton
import QtQuick
import qs.Commons as Commons
import "Plural.js" as Plural
import "Numbers.js" as Numbers

QtObject {
  id: root

  readonly property string language: "zh-CN"
  readonly property var registry: (typeof ShellBridge !== "undefined" && ShellBridge) ? ShellBridge.localeRegistry : ({})
  readonly property var localeSettings: registry[language] || ({})
  readonly property string formatLocale: localeSettings.formatLocale || "zh-CN"
  readonly property string decimal: localeSettings.decimal || "."
  readonly property string zeroDigit: localeSettings.zeroDigit || "0"
  readonly property bool rightToLeft: localeSettings.direction === "rtl"

  readonly property var englishStrings: (typeof ShellBridge !== "undefined" && ShellBridge) ? ShellBridge.i18nEn : ({})
  readonly property var languageStrings: (typeof ShellBridge !== "undefined" && ShellBridge) ? ShellBridge.i18nZh : ({})
  readonly property var strings: {
    var merged = ({})
    for (var k in root.englishStrings) merged[k] = root.englishStrings[k]
    for (var k2 in root.languageStrings) merged[k2] = root.languageStrings[k2]
    return merged
  }

  function t(key, fallback) {
    var value = root.strings[key]
    if (value && typeof value === "object") value = value.other
    if (typeof value === "string" && value.length > 0) return value
    return fallback !== undefined ? fallback : key
  }

  function tn(key, count, fallback) {
    var value = Plural.pick(root.languageStrings[key], root.language, count)
    if (typeof value !== "string" || value.length === 0) value = Plural.pick(root.englishStrings[key], "en", count)
    if (typeof value === "string" && value.length > 0) return value
    return fallback !== undefined ? fallback : key
  }

  function formatNumber(value, decimals) {
    return Numbers.format(value, decimals, root.decimal, root.zeroDigit)
  }
}
