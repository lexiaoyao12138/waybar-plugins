#include "shell_bridge.h"
#include "chinese_calendar.h"
#include "ipc_common.h"

#include <QClipboard>
#include <QCoreApplication>
#include <QDate>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QProcess>
#include <QRegularExpression>
#include <QSaveFile>
#include <QStandardPaths>

QVariantMap ShellBridge::calendarDate(int year, int month, int day) const {
    const auto date = chineseCalendarDate(QDate(year, month, day));
    return {
        {QStringLiteral("lunarLabel"), date.lunarLabel},
        {QStringLiteral("solarTerm"), date.solarTerm},
        {QStringLiteral("fullLabel"), date.fullLabel},
    };
}

ShellBridge::ShellBridge(QObject *parent)
    : QObject(parent)
    , m_dataDir(resolveDataDir()) {
    loadConfig();
    loadI18n();
    loadThemeColors();

    m_clockTimer.setSingleShot(true);
    connect(&m_clockTimer, &QTimer::timeout, this, &ShellBridge::onClockTick);
    updateClockBar(true);
}

QString ShellBridge::resolveDataDir() {
    const QString envShare = qEnvironmentVariable("OMARCHY_WAYBAR_SHARE");
    if (!envShare.isEmpty() && QFileInfo::exists(envShare + QStringLiteral("/qml/Main.qml"))) {
        return envShare;
    }

    const QString appDir = QCoreApplication::applicationDirPath();
    const QString installedShare = QDir(appDir + QStringLiteral("/../share/omarchy-waybar")).canonicalPath();
    if (!installedShare.isEmpty() && QFileInfo::exists(installedShare + QStringLiteral("/qml/Main.qml"))) {
        return installedShare;
    }

#ifdef OMARCHY_WAYBAR_SOURCE_DIR
    const QString srcDir = QStringLiteral(OMARCHY_WAYBAR_SOURCE_DIR);
    if (QFileInfo::exists(srcDir + QStringLiteral("/qml/Main.qml"))) {
        return srcDir;
    }
#endif

    return QDir::currentPath();
}

QString ShellBridge::resolveI18nDir(const QString &dataDir) {
    const QString direct = dataDir + QStringLiteral("/i18n");
    if (QFileInfo::exists(direct + QStringLiteral("/zh-CN/shell.json"))) {
        return direct;
    }
    const QString nested = dataDir + QStringLiteral("/omarchy-source/default/i18n");
    if (QFileInfo::exists(nested + QStringLiteral("/zh-CN/shell.json"))) {
        return nested;
    }
#ifdef OMARCHY_WAYBAR_SOURCE_DIR
    const QString srcNested = QStringLiteral(OMARCHY_WAYBAR_SOURCE_DIR) + QStringLiteral("/omarchy-source/default/i18n");
    if (QFileInfo::exists(srcNested + QStringLiteral("/zh-CN/shell.json"))) {
        return srcNested;
    }
#endif
    return direct;
}

QString ShellBridge::configFilePath() const {
    QString cfgHome = qEnvironmentVariable("XDG_CONFIG_HOME");
    if (cfgHome.isEmpty()) {
        cfgHome = QDir::homePath() + QStringLiteral("/.config");
    }
    return cfgHome + QStringLiteral("/omarchy-waybar/config.json");
}

QVariantMap ShellBridge::readJsonObjectFile(const QString &path) {
    QFile file(path);
    if (!file.open(QIODevice::ReadOnly)) {
        return {};
    }
    const QJsonDocument doc = QJsonDocument::fromJson(file.readAll());
    if (!doc.isObject()) {
        return {};
    }
    return doc.object().toVariantMap();
}

void ShellBridge::loadConfig() {
    m_clockSettings = {
        {QStringLiteral("format"), QStringLiteral("dddd HH:mm")},
        {QStringLiteral("formatAlt"), QStringLiteral("d MMMM 'W'ww yyyy")},
        {QStringLiteral("weekStartDay"), QStringLiteral("monday")},
        {QStringLiteral("birthYear"), 0},
        {QStringLiteral("lifeExpectancy"), 90},
    };

    const QVariantMap root = readJsonObjectFile(configFilePath());
    if (root.contains(QStringLiteral("barHeight"))) {
        const int h = root.value(QStringLiteral("barHeight")).toInt();
        if (h >= 20 && h <= 120) {
            m_barHeight = h;
        }
    }
    if (root.contains(QStringLiteral("clock"))) {
        const QVariantMap savedClock = root.value(QStringLiteral("clock")).toMap();
        for (auto it = savedClock.constBegin(); it != savedClock.constEnd(); ++it) {
            m_clockSettings.insert(it.key(), it.value());
        }
    }
}

void ShellBridge::saveConfig() const {
    const QString path = configFilePath();
    QDir().mkpath(QFileInfo(path).absolutePath());

    QJsonObject root;
    root.insert(QStringLiteral("barHeight"), m_barHeight);
    root.insert(QStringLiteral("clock"), QJsonObject::fromVariantMap(m_clockSettings));

    QSaveFile file(path);
    if (file.open(QIODevice::WriteOnly)) {
        file.write(QJsonDocument(root).toJson(QJsonDocument::Indented));
        file.commit();
    }
}

void ShellBridge::loadI18n() {
    const QString i18nDir = resolveI18nDir(m_dataDir);
    m_i18nEn = readJsonObjectFile(i18nDir + QStringLiteral("/en/shell.json"));
    m_i18nZh = readJsonObjectFile(i18nDir + QStringLiteral("/zh-CN/shell.json"));
    m_localeRegistry = readJsonObjectFile(i18nDir + QStringLiteral("/locales.json"));
}

void ShellBridge::loadThemeColors() {
    QString cfgHome = qEnvironmentVariable("XDG_CONFIG_HOME");
    if (cfgHome.isEmpty()) {
        cfgHome = QDir::homePath() + QStringLiteral("/.config");
    }
    const QString waybarCss = cfgHome + QStringLiteral("/omarchy-niri/omarchy/current/theme/waybar.css");
    QFile f(waybarCss);
    if (f.open(QIODevice::ReadOnly | QIODevice::Text)) {
        const QString text = QString::fromUtf8(f.readAll());
        static const QRegularExpression re(QStringLiteral("@define-color\\s+([a-zA-Z0-9_-]+)\\s+(#[0-9a-fA-F]{6,8})\\s*;"));
        auto it = re.globalMatch(text);
        while (it.hasNext()) {
            const auto match = it.next();
            const QString key = match.captured(1);
            const QString val = match.captured(2);
            if (key == QStringLiteral("background")) m_themeBackground = val;
            else if (key == QStringLiteral("foreground")) m_themeForeground = val;
            else if (key == QStringLiteral("accent")) m_themeAccent = val;
            else if (key == QStringLiteral("urgent")) m_themeUrgent = val;
            else if (key == QStringLiteral("muted")) m_themeMuted = val;
        }
    }
}

void ShellBridge::setLastCardRect(const QVariantMap &rect) {
    if (m_lastCardRect == rect) return;
    m_lastCardRect = rect;
    emit lastCardRectChanged();
}

void ShellBridge::openPanel(const QString &name) {
    if (name != QStringLiteral("clock") && name != QStringLiteral("audio") && name != QStringLiteral("network") && name != QStringLiteral("weather")
        && name != QStringLiteral("codex") && name != QStringLiteral("antigravity-gemini") && name != QStringLiteral("antigravity-claude")) {
        return;
    }
    if (m_activePanel == name) {
        return;
    }
    m_activePanel = name;
    emit activePanelChanged();
    updateClockBar(false);
}

void ShellBridge::closePanel() {
    if (m_activePanel.isEmpty()) {
        return;
    }
    m_activePanel.clear();
    emit activePanelChanged();
    updateClockBar(false);
}

void ShellBridge::togglePanel(const QString &name) {
    if (m_activePanel == name) {
        closePanel();
    } else {
        openPanel(name);
    }
}

bool ShellBridge::switchPanel(int direction) {
    static const QStringList order = {
        QStringLiteral("clock"),
        QStringLiteral("weather"),
        QStringLiteral("network"),
        QStringLiteral("audio"),
    };
    const int idx = order.indexOf(m_activePanel);
    if (idx < 0) {
        openPanel(order.first());
        return true;
    }
    const int step = direction < 0 ? -1 : 1;
    const int next = (idx + step + order.size()) % order.size();
    openPanel(order.at(next));
    return true;
}

void ShellBridge::updateClockSettings(const QVariantMap &patch) {
    bool changed = false;
    for (auto it = patch.constBegin(); it != patch.constEnd(); ++it) {
        if (m_clockSettings.value(it.key()) != it.value()) {
            m_clockSettings.insert(it.key(), it.value());
            changed = true;
        }
    }
    if (!changed) return;
    saveConfig();
    emit clockSettingsChanged();
    updateClockBar(true);
}

bool ShellBridge::formatNeedsSeconds(const QString &format) {
    QString stripped = format;
    stripped.remove(QRegularExpression(QStringLiteral("'[^']*'?")));
    return stripped.contains(QLatin1Char('s'));
}

QStringList ShellBridge::clockFormatRing(const QString &configured, const QString &configuredAlt) {
    static const QStringList presets = {
        QStringLiteral("dddd HH:mm"),
        QStringLiteral("dddd h:mm AP"),
        QStringLiteral("dddd HH:mm:ss"),
        QStringLiteral("dddd h:mm:ss AP"),
        QStringLiteral("HH:mm"),
        QStringLiteral("h:mm AP"),
        QStringLiteral("ddd d MMM HH:mm"),
        QStringLiteral("ddd d MMM h:mm AP"),
        QStringLiteral("d MMMM 'W'ww yyyy"),
        QStringLiteral("yyyy-MM-dd HH:mm"),
    };
    QStringList ring;
    for (const QString &p : presets) {
        if (!p.isEmpty() && !ring.contains(p)) ring.append(p);
    }
    if (!configuredAlt.isEmpty() && !ring.contains(configuredAlt)) ring.append(configuredAlt);
    if (!configured.isEmpty() && !ring.contains(configured)) ring.append(configured);
    if (ring.isEmpty()) ring.append(QStringLiteral("HH:mm"));
    return ring;
}

void ShellBridge::cycleClockFormat() {
    const QString current = m_clockSettings.value(QStringLiteral("format"), QStringLiteral("dddd HH:mm")).toString();
    const QString alt = m_clockSettings.value(QStringLiteral("formatAlt")).toString();
    const QStringList ring = clockFormatRing(current, alt);
    const int idx = ring.indexOf(current);
    const QString next = ring.at((idx + 1) % ring.size());
    if (next == current) return;
    updateClockSettings({{QStringLiteral("format"), next}});
}

void ShellBridge::openTimezonePicker() {
    auto *proc = new QProcess(this);
    const QString script = QStringLiteral(
        "tz=$(timedatectl list-timezones | fuzzel --dmenu --prompt '选择时区: ' --width 42 --lines 16) || exit 0; "
        "[ -n \"$tz\" ] || exit 0; "
        "if pkexec timedatectl set-timezone \"$tz\"; then "
        "  notify-send '时区已更新' \"$tz\" 2>/dev/null || true; "
        "fi");
    connect(proc, &QProcess::finished, this, [this, proc](int, QProcess::ExitStatus) {
        proc->deleteLater();
        updateClockBar(true);
        emit clockRefreshRequested();
    });
    proc->start(QStringLiteral("bash"), {QStringLiteral("-c"), script});
}

void ShellBridge::copyToClipboard(const QString &text) {
    if (QClipboard *cb = QGuiApplication::clipboard()) {
        cb->setText(text, QClipboard::Clipboard);
    }
}

void ShellBridge::execDetached(const QString &command) {
    if (command.trimmed().isEmpty()) return;
    QProcess::startDetached(QStringLiteral("bash"), {QStringLiteral("-lc"), command});
}

void ShellBridge::execArgv(const QStringList &argv) {
    if (argv.isEmpty()) return;
    QStringList args = {QStringLiteral("-lc"), QStringLiteral("exec \"$@\""), QStringLiteral("bash")};
    args.append(argv);
    QProcess::startDetached(QStringLiteral("bash"), args);
}

void ShellBridge::onClockTick() {
    updateClockBar(true);
}

void ShellBridge::updateClockBar(bool scheduleNext) {
    const QDateTime now = QDateTime::currentDateTime();
    const QString fmt = m_clockSettings.value(QStringLiteral("format"), QStringLiteral("dddd HH:mm")).toString();
    const int weekNum = now.date().weekNumber();
    const QString weekStr = QString::number(weekNum).rightJustified(2, QLatin1Char('0'));

    QString resolvedFmt = fmt;
    resolvedFmt.replace(QStringLiteral("ww"), weekStr);

    const QLocale zhLocale(QLocale::Chinese, QLocale::China);
    const QString text = zhLocale.toString(now, resolvedFmt);
    const QString tooltip = m_i18nZh.value(QStringLiteral("clock.toggleFormat"),
        QStringLiteral("左键打开日历 · 右键切换格式 · 中键设置时区")).toString()
        + QStringLiteral("\n") + now.date().toString(QStringLiteral("yyyy年M月d日"));

    QStringList classes;
    if (m_activePanel == QStringLiteral("clock")) {
        classes.append(QStringLiteral("active"));
    }

    const QByteArray line = Ipc::makeBarLine(text, tooltip, classes);
    if (line != m_clockBarLine) {
        m_clockBarLine = line;
        emit clockBarLineChanged(m_clockBarLine);
    }

    if (scheduleNext) {
        const qint64 step = formatNeedsSeconds(fmt) ? 1000 : 60000;
        const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();
        const int delay = static_cast<int>(step - (nowMs % step));
        m_clockTimer.start(qMax(50, delay));
    }
}
