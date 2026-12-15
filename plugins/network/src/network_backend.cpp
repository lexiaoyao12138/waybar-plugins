#include "network_backend.h"
#include "ipc_common.h"

#include <QDBusConnection>
#include <QDBusInterface>
#include <QDBusReply>
#include <QDateTime>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <QtMath>

namespace {

const char kSummaryCmd[] =
    "nmcli -t -e no -f DEVICE,TYPE,STATE,CONNECTION device status 2>/dev/null || true; "
    "printf '\\n__OMARCHY_SEP__\\n'; "
    "dev=$(nmcli -t -e no -f DEVICE,TYPE,STATE device status 2>/dev/null | awk -F: '$2 == \"wifi\" && $3 == \"connected\" { print $1; exit }'); "
    "if [ -n \"$dev\" ]; then nmcli -t -e no -f IN-USE,SIGNAL dev wifi list ifname \"$dev\" --rescan no 2>/dev/null || true; fi; "
    "printf '\\n__OMARCHY_SEP__\\n'; "
    "ip -j route get 1.1.1.1 2>/dev/null || echo '[]'";

const char kDetailsCmd[] =
    "route_json=$(ip -j route get 1.1.1.1 2>/dev/null || echo '[]'); "
    "printf '%s\\n__OMARCHY_SEP__\\n' \"$route_json\"; "
    "iface=$(printf '%s' \"$route_json\" | jq -r '.[0].dev // \"\"' 2>/dev/null || true); "
    "if [ -n \"$iface\" ]; then "
    "  ip -j addr show \"$iface\" 2>/dev/null || echo '[]'; "
    "  printf '\\n__OMARCHY_SEP__\\n'; "
    "  if [ -d \"/sys/class/net/$iface/wireless\" ]; then "
    "    echo 'wifi'; "
    "    iw dev \"$iface\" link 2>/dev/null || true; "
    "  else "
    "    echo 'ethernet'; "
    "    cat \"/sys/class/net/$iface/speed\" 2>/dev/null || true; "
    "  fi; "
    "  printf '\\n__OMARCHY_SEP__\\n'; "
    "  ping -n -c 1 -W 1 1.1.1.1 2>/dev/null || true; "
    "else "
    "  printf '[]\\n__OMARCHY_SEP__\\n\\n__OMARCHY_SEP__\\n'; "
    "fi";

const char kWifiListCmd[] =
    "nmcli -t -e no -f UUID,TYPE,NAME connection show 2>/dev/null || true; "
    "printf '\\n__OMARCHY_SEP__\\n'; "
    "nmcli -t -e no -f IN-USE,SIGNAL,SECURITY,SSID dev wifi list --rescan no 2>/dev/null || true";

} // namespace

NetworkBackend::NetworkBackend(QObject *parent)
    : QObject(parent) {
    m_monDebounceTimer.setSingleShot(true);
    m_monDebounceTimer.setInterval(100);
    connect(&m_monDebounceTimer, &QTimer::timeout, this, &NetworkBackend::refreshSummary);

    m_monRestartTimer.setSingleShot(true);
    m_monRestartTimer.setInterval(2000);
    connect(&m_monRestartTimer, &QTimer::timeout, this, &NetworkBackend::startMonitor);

    m_detailsTimer.setInterval(1500);
    connect(&m_detailsTimer, &QTimer::timeout, this, &NetworkBackend::pollDetails);

    m_portalPollTimer.setInterval(5000);
    connect(&m_portalPollTimer, &QTimer::timeout, this, &NetworkBackend::checkConnectivity);

    m_actionTimeoutTimer.setSingleShot(true);
    m_actionTimeoutTimer.setInterval(30000);
    connect(&m_actionTimeoutTimer, &QTimer::timeout, this, &NetworkBackend::onActionTimeout);

    updateBarLine();
    startMonitor();
    refreshSummary();
}

NetworkBackend::~NetworkBackend() {
    auto stopProc = [](QProcess *p) {
        if (p && p->state() != QProcess::NotRunning) {
            p->terminate();
            if (!p->waitForFinished(200)) p->kill();
        }
    };
    stopProc(m_monProc);
    stopProc(m_summaryProc);
    stopProc(m_detailsProc);
    stopProc(m_wifiListProc);
    stopProc(m_rescanProc);
    stopProc(m_actionProc);
}

QProcessEnvironment NetworkBackend::utf8Env() {
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    env.insert(QStringLiteral("LC_ALL"), QStringLiteral("C.UTF-8"));
    return env;
}

bool NetworkBackend::hasInternetPing() const {
    if (m_connectivity == QStringLiteral("portal") ||
        m_connectivity == QStringLiteral("limited") ||
        m_connectivity == QStringLiteral("none")) {
        return false;
    }
    return !m_internetPingSamples.isEmpty();
}

void NetworkBackend::setPanelOpen(bool open) {
    if (m_panelOpen == open) return;
    m_panelOpen = open;
    updateBarLine();
    if (open) {
        refresh(true);
        m_detailsTimer.start();
    } else {
        m_detailsTimer.stop();
        cancelPasswordPrompt();
        resetLiveMetrics();
    }
}

void NetworkBackend::resetLiveMetrics() {
    m_prevSampleSec = 0.0;
    m_downloadRate = 0.0;
    m_uploadRate = 0.0;
    m_pingIface.clear();
    m_internetPingSamples.clear();
    m_internetPingLatency = -1.0;
    m_internetPingPacketLoss = 0;
    emit detailsChanged();
}

void NetworkBackend::startMonitor() {
    if (m_monProc) {
        m_monProc->deleteLater();
        m_monProc = nullptr;
    }
    m_monProc = new QProcess(this);
    m_monProc->setProcessEnvironment(utf8Env());
    connect(m_monProc, &QProcess::readyReadStandardOutput, this, &NetworkBackend::onMonitorReadyRead);
    connect(m_monProc, &QProcess::finished, this, &NetworkBackend::onMonitorFinished);
    m_monProc->start(QStringLiteral("nmcli"), {QStringLiteral("monitor")});
}

void NetworkBackend::onMonitorReadyRead() {
    m_monProc->readAllStandardOutput();
    m_monDebounceTimer.start();
    if (m_panelOpen && m_wifiStationAvailable) {
        readWifiList();
    }
}

void NetworkBackend::onMonitorFinished(int, QProcess::ExitStatus) {
    m_monRestartTimer.start();
}

void NetworkBackend::queryNmDbusProperties() {
    auto bus = QDBusConnection::systemBus();
    if (!bus.isConnected()) {
        m_nmAvailable = false;
        return;
    }
    QDBusInterface props(QStringLiteral("org.freedesktop.NetworkManager"),
                         QStringLiteral("/org/freedesktop/NetworkManager"),
                         QStringLiteral("org.freedesktop.DBus.Properties"), bus);
    if (!props.isValid()) {
        m_nmAvailable = false;
        return;
    }
    props.setTimeout(200);
    m_nmAvailable = true;

    const QDBusReply<QVariant> wifiReply = props.call(QStringLiteral("Get"),
                                                      QStringLiteral("org.freedesktop.NetworkManager"),
                                                      QStringLiteral("WirelessEnabled"));
    if (wifiReply.isValid()) {
        m_wifiEnabled = wifiReply.value().toBool();
    }

    const QDBusReply<QVariant> checkAvail = props.call(QStringLiteral("Get"),
                                                       QStringLiteral("org.freedesktop.NetworkManager"),
                                                       QStringLiteral("ConnectivityCheckAvailable"));
    const QDBusReply<QVariant> checkEnabled = props.call(QStringLiteral("Get"),
                                                         QStringLiteral("org.freedesktop.NetworkManager"),
                                                         QStringLiteral("ConnectivityCheckEnabled"));
    const bool checksOn = (!checkAvail.isValid() || checkAvail.value().toBool()) &&
                          (!checkEnabled.isValid() || checkEnabled.value().toBool());

    if (m_kind == QStringLiteral("disconnected")) {
        m_connectivity = QStringLiteral("none");
    } else if (!checksOn) {
        m_connectivity = QStringLiteral("unknown");
    } else {
        const QDBusReply<QVariant> connReply = props.call(QStringLiteral("Get"),
                                                          QStringLiteral("org.freedesktop.NetworkManager"),
                                                          QStringLiteral("Connectivity"));
        const uint code = connReply.isValid() ? connReply.value().toUInt() : 0;
        if (code == 2) m_connectivity = QStringLiteral("portal");
        else if (code == 3) m_connectivity = QStringLiteral("limited");
        else if (code == 4) m_connectivity = QStringLiteral("full");
        else if (code == 1) m_connectivity = QStringLiteral("none");
        else m_connectivity = QStringLiteral("unknown");
    }

    if (restricted() && !m_portalPollTimer.isActive()) {
        m_portalPollTimer.start();
    } else if (!restricted() && m_portalPollTimer.isActive()) {
        m_portalPollTimer.stop();
    }
}

void NetworkBackend::refresh(bool scanWifi) {
    checkConnectivity();
    refreshSummary();
    if (m_panelOpen) {
        pollDetails();
        readWifiList();
        if (scanWifi && m_wifiStationAvailable) {
            startRescan();
        }
    }
}

void NetworkBackend::refreshSummary() {
    if (m_summaryProc && m_summaryProc->state() != QProcess::NotRunning) {
        m_summaryQueued = true;
        return;
    }
    if (!m_summaryProc) {
        m_summaryProc = new QProcess(this);
        m_summaryProc->setProcessEnvironment(utf8Env());
        connect(m_summaryProc, &QProcess::finished, this, &NetworkBackend::onSummaryFinished);
    }
    m_summaryQueued = false;
    m_summaryProc->start(QStringLiteral("bash"), {QStringLiteral("-c"), QString::fromLatin1(kSummaryCmd)});
}

void NetworkBackend::onSummaryFinished(int, QProcess::ExitStatus) {
    const QByteArray raw = m_summaryProc->readAllStandardOutput();
    const QList<QByteArray> lines = raw.split('\n');
    QList<QByteArray> sections;
    QByteArray cur;
    for (const QByteArray &l : lines) {
        if (l == "__OMARCHY_SEP__") {
            sections.append(cur.trimmed());
            cur.clear();
        } else {
            if (!cur.isEmpty()) cur.append('\n');
            cur.append(l);
        }
    }
    sections.append(cur.trimmed());

    bool hasWifiDev = false;
    QString wifiDev;
    QString wifiSsid;
    bool wifiConnected = false;
    bool ethConnected = false;

    if (sections.size() >= 1) {
        const QString devText = QString::fromUtf8(sections[0]);
        for (const QString &row : devText.split(QLatin1Char('\n'), Qt::SkipEmptyParts)) {
            const QStringList cols = row.split(QLatin1Char(':'));
            if (cols.size() < 4) continue;
            const QString dev = cols[0];
            const QString type = cols[1];
            const QString state = cols[2];
            const QString conn = cols.mid(3).join(QLatin1Char(':'));

            if (type == QStringLiteral("wifi")) {
                hasWifiDev = true;
                if (state.startsWith(QStringLiteral("connected"))) {
                    wifiConnected = true;
                    wifiDev = dev;
                    wifiSsid = conn;
                } else if (wifiDev.isEmpty()) {
                    wifiDev = dev;
                }
            } else if (type == QStringLiteral("ethernet") && state.startsWith(QStringLiteral("connected"))) {
                ethConnected = true;
            }
        }
    }

    int signal = -1;
    if (sections.size() >= 2 && wifiConnected) {
        const QString sigText = QString::fromUtf8(sections[1]);
        for (const QString &row : sigText.split(QLatin1Char('\n'), Qt::SkipEmptyParts)) {
            const QString trimmed = row.trimmed();
            if (trimmed.startsWith(QStringLiteral("*:"))) {
                bool ok = false;
                const int val = trimmed.mid(2).toInt(&ok);
                if (ok) signal = val;
                break;
            }
        }
    }

    QString summaryIp;
    if (sections.size() >= 3) {
        const QJsonArray routeArr = QJsonDocument::fromJson(sections[2]).array();
        if (!routeArr.isEmpty()) {
            summaryIp = routeArr.first().toObject().value(QStringLiteral("prefsrc")).toString();
        }
    }

    m_wifiStationAvailable = hasWifiDev;
    m_wifiDevice = wifiDev;
    if (ethConnected) {
        m_kind = QStringLiteral("ethernet");
        m_connectedSsid.clear();
        m_signalStrength = -1;
    } else if (wifiConnected) {
        m_kind = QStringLiteral("wifi");
        m_connectedSsid = wifiSsid;
        m_signalStrength = signal;
    } else {
        m_kind = QStringLiteral("disconnected");
        m_connectedSsid.clear();
        m_signalStrength = -1;
    }
    m_summaryIp = summaryIp;

    queryNmDbusProperties();
    m_icon = connectionIconFor(m_kind, m_signalStrength, m_connectivity);

    emit stateChanged();
    updateBarLine();

    if (m_summaryQueued) {
        m_summaryQueued = false;
        refreshSummary();
    }
}

void NetworkBackend::pollDetails() {
    if (!m_panelOpen) return;
    if (m_detailsProc && m_detailsProc->state() != QProcess::NotRunning) return;
    if (!m_detailsProc) {
        m_detailsProc = new QProcess(this);
        m_detailsProc->setProcessEnvironment(utf8Env());
        connect(m_detailsProc, &QProcess::finished, this, &NetworkBackend::onDetailsFinished);
    }
    m_detailsProc->start(QStringLiteral("bash"), {QStringLiteral("-c"), QString::fromLatin1(kDetailsCmd)});
}

void NetworkBackend::onDetailsFinished(int, QProcess::ExitStatus) {
    const QByteArray raw = m_detailsProc->readAllStandardOutput();
    const QList<QByteArray> lines = raw.split('\n');
    QList<QByteArray> sections;
    QByteArray cur;
    for (const QByteArray &l : lines) {
        if (l == "__OMARCHY_SEP__") {
            sections.append(cur.trimmed());
            cur.clear();
        } else {
            if (!cur.isEmpty()) cur.append('\n');
            cur.append(l);
        }
    }
    sections.append(cur.trimmed());
    if (sections.size() < 4) return;

    const QJsonArray routeArr = QJsonDocument::fromJson(sections[0]).array();
    if (routeArr.isEmpty()) {
        m_info.clear();
        resetLiveMetrics();
        return;
    }

    const QJsonObject routeObj = routeArr.first().toObject();
    const QString iface = routeObj.value(QStringLiteral("dev")).toString();
    if (iface.isEmpty()) {
        m_info.clear();
        resetLiveMetrics();
        return;
    }

    const QString gw = routeObj.value(QStringLiteral("gateway")).toString();
    const QString srcIp = routeObj.value(QStringLiteral("prefsrc")).toString();

    QVariantMap nextInfo;
    nextInfo.insert(QStringLiteral("iface"), iface);
    nextInfo.insert(QStringLiteral("ip"), srcIp);
    nextInfo.insert(QStringLiteral("gateway"), gw);

    // Read rx/tx bytes directly from /sys
    auto readSysStr = [](const QString &path) -> QString {
        QFile f(path);
        if (f.open(QIODevice::ReadOnly | QIODevice::Text)) {
            return QString::fromUtf8(f.readAll()).trimmed();
        }
        return {};
    };

    const QString rxStr = readSysStr(QStringLiteral("/sys/class/net/") + iface + QStringLiteral("/statistics/rx_bytes"));
    const QString txStr = readSysStr(QStringLiteral("/sys/class/net/") + iface + QStringLiteral("/statistics/tx_bytes"));
    if (!rxStr.isEmpty()) nextInfo.insert(QStringLiteral("rx_bytes"), rxStr.toDouble());
    if (!txStr.isEmpty()) nextInfo.insert(QStringLiteral("tx_bytes"), txStr.toDouble());

    // Link type & details
    const QString linkSec = QString::fromUtf8(sections[2]);
    const QStringList linkLines = linkSec.split(QLatin1Char('\n'));
    const QString linkType = linkLines.isEmpty() ? QString() : linkLines.first().trimmed();
    nextInfo.insert(QStringLiteral("type"), linkType);

    if (linkType == QStringLiteral("ethernet")) {
        const QString speed = linkLines.size() > 1 ? linkLines[1].trimmed() : QString();
        if (!speed.isEmpty()) nextInfo.insert(QStringLiteral("speed"), speed);
    } else if (linkType == QStringLiteral("wifi")) {
        for (const QString &l : linkLines) {
            const QString t = l.trimmed();
            if (t.startsWith(QStringLiteral("SSID:"))) {
                nextInfo.insert(QStringLiteral("ssid"), t.mid(5).trimmed());
                break;
            }
        }
    }

    m_info = nextInfo;

    // Throughput delta
    const double nowSec = QDateTime::currentMSecsSinceEpoch() / 1000.0;
    const double rx = rxStr.toDouble();
    const double tx = txStr.toDouble();
    if (iface != m_prevIface || m_prevSampleSec <= 0.0) {
        m_prevIface = iface;
        m_prevRxBytes = rx;
        m_prevTxBytes = tx;
        m_prevSampleSec = nowSec;
        m_downloadRate = 0.0;
        m_uploadRate = 0.0;
    } else {
        const double dt = nowSec - m_prevSampleSec;
        if (dt > 0.0) {
            m_downloadRate = qMax(0.0, (rx - m_prevRxBytes) / dt);
            m_uploadRate = qMax(0.0, (tx - m_prevTxBytes) / dt);
        }
        m_prevRxBytes = rx;
        m_prevTxBytes = tx;
        m_prevSampleSec = nowSec;
    }

    // Ping 24-sample history / 5-sample average
    if (iface != m_pingIface) {
        m_pingIface = iface;
        m_internetPingSamples.clear();
    }
    const QString pingOut = QString::fromUtf8(sections[3]);
    static const QRegularExpression pingRe(QStringLiteral("time[=<]([0-9]+(?:\\.[0-9]+)?)\\s*ms"));
    const auto match = pingRe.match(pingOut);
    const double pingMs = match.hasMatch() ? match.captured(1).toDouble() : -1.0;
    m_internetPingSamples.append(pingMs);
    while (m_internetPingSamples.size() > 24) {
        m_internetPingSamples.removeFirst();
    }

    double sum = 0.0;
    int validCount = 0;
    const int startIdx = qMax(0, m_internetPingSamples.size() - 5);
    for (int i = startIdx; i < m_internetPingSamples.size(); ++i) {
        if (m_internetPingSamples[i] >= 0.0) {
            sum += m_internetPingSamples[i];
            ++validCount;
        }
    }
    m_internetPingLatency = validCount > 0 ? (sum / validCount) : -1.0;

    int lost = 0;
    for (double s : m_internetPingSamples) {
        if (s < 0.0) ++lost;
    }
    m_internetPingPacketLoss = m_internetPingSamples.isEmpty()
        ? 0
        : qRound((static_cast<double>(lost) / m_internetPingSamples.size()) * 100.0);

    emit detailsChanged();
}

void NetworkBackend::startRescan() {
    if (!m_wifiStationAvailable || !m_wifiEnabled) return;
    if (m_rescanProc && m_rescanProc->state() != QProcess::NotRunning) return;
    if (!m_rescanProc) {
        m_rescanProc = new QProcess(this);
        m_rescanProc->setProcessEnvironment(utf8Env());
        connect(m_rescanProc, &QProcess::finished, this, &NetworkBackend::onRescanFinished);
    }
    m_scanning = true;
    emit wifiListChanged();
    m_rescanProc->start(QStringLiteral("nmcli"), {QStringLiteral("device"), QStringLiteral("wifi"), QStringLiteral("rescan")});
}

void NetworkBackend::onRescanFinished(int, QProcess::ExitStatus) {
    m_scanning = false;
    readWifiList();
}

void NetworkBackend::readWifiList() {
    if (!m_wifiStationAvailable) {
        if (!m_wifiNetworks.isEmpty()) {
            m_wifiNetworks.clear();
            emit wifiListChanged();
        }
        return;
    }
    if (m_wifiListProc && m_wifiListProc->state() != QProcess::NotRunning) {
        m_wifiListQueued = true;
        return;
    }
    if (!m_wifiListProc) {
        m_wifiListProc = new QProcess(this);
        m_wifiListProc->setProcessEnvironment(utf8Env());
        connect(m_wifiListProc, &QProcess::finished, this, &NetworkBackend::onWifiListFinished);
    }
    m_wifiListQueued = false;
    m_wifiListProc->start(QStringLiteral("bash"), {QStringLiteral("-c"), QString::fromLatin1(kWifiListCmd)});
}

void NetworkBackend::onWifiListFinished(int, QProcess::ExitStatus) {
    const QByteArray raw = m_wifiListProc->readAllStandardOutput();
    const QList<QByteArray> lines = raw.split('\n');
    QList<QByteArray> sections;
    QByteArray cur;
    for (const QByteArray &l : lines) {
        if (l == "__OMARCHY_SEP__") {
            sections.append(cur.trimmed());
            cur.clear();
        } else {
            if (!cur.isEmpty()) cur.append('\n');
            cur.append(l);
        }
    }
    sections.append(cur.trimmed());

    QHash<QString, QString> knownUuids;
    if (sections.size() >= 1) {
        const QString connText = QString::fromUtf8(sections[0]);
        for (const QString &row : connText.split(QLatin1Char('\n'), Qt::SkipEmptyParts)) {
            const QStringList cols = row.split(QLatin1Char(':'));
            if (cols.size() >= 3 && cols[1] == QStringLiteral("802-11-wireless")) {
                const QString name = cols.mid(2).join(QLatin1Char(':'));
                if (!name.isEmpty()) knownUuids.insert(name, cols[0]);
            }
        }
    }
    m_knownProfileUuids = knownUuids;

    struct WifiEntry {
        bool connected = false;
        bool known = false;
        QString ssid;
        int signal = 0;
        QString security;
        bool enterprise = false;
        bool requiresCredentials = false;
    };

    QHash<QString, WifiEntry> dedup;
    if (sections.size() >= 2) {
        const QString scanText = QString::fromUtf8(sections[1]);
        for (const QString &row : scanText.split(QLatin1Char('\n'), Qt::SkipEmptyParts)) {
            const QStringList cols = row.split(QLatin1Char(':'));
            if (cols.size() < 4) continue;
            const bool inUse = (cols[0].trimmed() == QStringLiteral("*"));
            const int signal = cols[1].toInt();
            const QString secRaw = cols[2].trimmed();
            const QString ssid = cols.mid(3).join(QLatin1Char(':'));
            if (ssid.isEmpty()) continue;

            const QString secUpper = secRaw.toUpper();
            const bool isEnterprise = secUpper.contains(QStringLiteral("802.1X")) || secUpper.contains(QStringLiteral("EAP"));
            const bool isOpen = secRaw.isEmpty() || secRaw == QStringLiteral("--") || secUpper == QStringLiteral("OWE");
            const bool isKnown = knownUuids.contains(ssid) || inUse;

            if (dedup.contains(ssid)) {
                WifiEntry existing = dedup.value(ssid);
                if (inUse || (!existing.connected && signal > existing.signal)) {
                    existing.connected = existing.connected || inUse;
                    existing.signal = qMax(existing.signal, signal);
                    existing.security = secRaw;
                    existing.enterprise = isEnterprise;
                    existing.requiresCredentials = !isOpen;
                    existing.known = isKnown;
                    dedup.insert(ssid, existing);
                }
            } else {
                WifiEntry e;
                e.connected = inUse;
                e.known = isKnown;
                e.ssid = ssid;
                e.signal = signal;
                e.security = secRaw;
                e.enterprise = isEnterprise;
                e.requiresCredentials = !isOpen;
                dedup.insert(ssid, e);
            }
        }
    }

    QList<WifiEntry> sorted = dedup.values();
    std::sort(sorted.begin(), sorted.end(), [](const WifiEntry &a, const WifiEntry &b) {
        if (a.connected != b.connected) return a.connected;
        if (a.known != b.known) return a.known;
        if (a.signal != b.signal) return a.signal > b.signal;
        return a.ssid < b.ssid;
    });

    QVariantList nextList;
    for (const WifiEntry &e : sorted) {
        QVariantMap row;
        row.insert(QStringLiteral("connected"), e.connected);
        row.insert(QStringLiteral("known"), e.known);
        row.insert(QStringLiteral("ssid"), e.ssid);
        row.insert(QStringLiteral("signal"), e.signal);
        row.insert(QStringLiteral("security"), e.security);
        row.insert(QStringLiteral("enterprise"), e.enterprise);
        row.insert(QStringLiteral("requiresCredentials"), e.requiresCredentials);
        row.insert(QStringLiteral("canForget"), e.known && !e.connected);
        nextList.append(row);
    }

    m_wifiNetworks = nextList;
    emit wifiListChanged();

    if (m_wifiListQueued) {
        m_wifiListQueued = false;
        readWifiList();
    }
}

void NetworkBackend::toggleWifi() {
    if (!m_nmAvailable || !m_wifiStationAvailable) return;
    const bool next = !m_wifiEnabled;
    m_wifiEnabled = next;
    emit stateChanged();
    QProcess::startDetached(QStringLiteral("nmcli"),
                            {QStringLiteral("radio"), QStringLiteral("wifi"), next ? QStringLiteral("on") : QStringLiteral("off")});
}

void NetworkBackend::checkConnectivity() {
    auto bus = QDBusConnection::systemBus();
    if (!bus.isConnected()) return;
    QDBusInterface nm(QStringLiteral("org.freedesktop.NetworkManager"),
                      QStringLiteral("/org/freedesktop/NetworkManager"),
                      QStringLiteral("org.freedesktop.NetworkManager"), bus);
    if (nm.isValid()) {
        nm.asyncCall(QStringLiteral("CheckConnectivity"));
    }
}

void NetworkBackend::openCaptivePortal() {
    if (!hasCaptivePortal()) return;
    QProcess::startDetached(QStringLiteral("xdg-open"), {QStringLiteral("http://ping.omacom.io/nm-check.txt")});
    m_portalPollTimer.start();
}

void NetworkBackend::openPasswordPrompt(const QString &ssid) {
    m_passwordSsid = ssid;
    emit actionChanged();
}

void NetworkBackend::cancelPasswordPrompt() {
    if (m_passwordSsid.isEmpty()) return;
    m_passwordSsid.clear();
    emit actionChanged();
}

void NetworkBackend::connectKnownOrOpen(const QString &ssid) {
    if (busy() || ssid.isEmpty()) return;
    m_actionSsid = ssid;
    m_actionKind = QStringLiteral("connect");
    m_actionUsedPrompt = false;
    m_failureSsid.clear();
    m_failureReason.clear();
    emit actionChanged();

    if (!m_actionProc) {
        m_actionProc = new QProcess(this);
        m_actionProc->setProcessEnvironment(utf8Env());
        connect(m_actionProc, &QProcess::finished, this, &NetworkBackend::onActionFinished);
    }

    m_actionTimeoutTimer.start();
    if (m_knownProfileUuids.contains(ssid)) {
        m_actionProc->start(QStringLiteral("nmcli"),
                            {QStringLiteral("connection"), QStringLiteral("up"), QStringLiteral("uuid"), m_knownProfileUuids.value(ssid)});
    } else {
        m_actionProc->start(QStringLiteral("nmcli"),
                            {QStringLiteral("device"), QStringLiteral("wifi"), QStringLiteral("connect"), ssid});
    }
}

void NetworkBackend::connectWithPassphrase(const QString &ssid, const QString &passphrase) {
    if (busy() || ssid.isEmpty() || passphrase.isEmpty()) return;
    m_actionSsid = ssid;
    m_actionKind = QStringLiteral("connect");
    m_actionUsedPrompt = true;
    m_failureSsid.clear();
    m_failureReason.clear();
    emit actionChanged();

    if (!m_actionProc) {
        m_actionProc = new QProcess(this);
        m_actionProc->setProcessEnvironment(utf8Env());
        connect(m_actionProc, &QProcess::finished, this, &NetworkBackend::onActionFinished);
    }

    const QString existingUuid = m_knownProfileUuids.value(ssid);
    const QString script = QStringLiteral(
        "IFS= read -r pw; "
        "u=\"$2\"; created=0; "
        "if [ -z \"$u\" ]; then "
        "  u=$(uuidgen); created=1; "
        "  nmcli connection add type wifi con-name \"$1\" ssid \"$1\" connection.uuid \"$u\" "
        "    wifi-sec.key-mgmt wpa-psk >/dev/null || exit 1; "
        "fi; "
        "printf 'set 802-11-wireless-security.key-mgmt wpa-psk\\nset 802-11-wireless-security.psk %s\\nsave\\nquit\\n' \"$pw\" "
        "  | nmcli connection edit uuid \"$u\" >/dev/null "
        "  && nmcli connection up uuid \"$u\" "
        "  || { [ \"$created\" -eq 1 ] && nmcli connection delete uuid \"$u\" >/dev/null 2>&1; exit 1; }");

    m_actionTimeoutTimer.start();
    m_actionProc->start(QStringLiteral("bash"),
                        {QStringLiteral("-c"), script, QStringLiteral("nmcli-psk"), ssid, existingUuid});
    m_actionProc->write(passphrase.toUtf8() + '\n');
    m_actionProc->closeWriteChannel();
}

void NetworkBackend::connectEnterprise(const QString &ssid, const QString &identity, const QString &passphrase) {
    if (busy() || ssid.isEmpty() || identity.isEmpty() || passphrase.isEmpty()) return;
    m_actionSsid = ssid;
    m_actionKind = QStringLiteral("connect");
    m_actionUsedPrompt = true;
    m_failureSsid.clear();
    m_failureReason.clear();
    emit actionChanged();

    if (!m_actionProc) {
        m_actionProc = new QProcess(this);
        m_actionProc->setProcessEnvironment(utf8Env());
        connect(m_actionProc, &QProcess::finished, this, &NetworkBackend::onActionFinished);
    }

    const QString script = QStringLiteral(
        "u=$(uuidgen); IFS= read -r pw; "
        "nmcli connection add type wifi con-name \"$1\" ssid \"$1\" connection.uuid \"$u\" "
        "  wifi-sec.key-mgmt wpa-eap 802-1x.eap peap 802-1x.phase2-auth mschapv2 "
        "  802-1x.identity \"$2\" 802-1x.auth-timeout 8 >/dev/null "
        "&& printf 'set 802-1x.password %s\\nsave\\nquit\\n' \"$pw\" | nmcli connection edit uuid \"$u\" >/dev/null "
        "&& nmcli connection up uuid \"$u\" "
        "|| { nmcli connection delete uuid \"$u\" >/dev/null 2>&1; false; }");

    m_actionTimeoutTimer.start();
    m_actionProc->start(QStringLiteral("bash"),
                        {QStringLiteral("-c"), script, QStringLiteral("nmcli-eap"), ssid, identity});
    m_actionProc->write(passphrase.toUtf8() + '\n');
    m_actionProc->closeWriteChannel();
}

void NetworkBackend::disconnectWifi() {
    if (busy() || m_wifiDevice.isEmpty()) return;
    m_actionSsid = m_connectedSsid;
    m_actionKind = QStringLiteral("disconnect");
    m_actionUsedPrompt = false;
    m_failureSsid.clear();
    m_failureReason.clear();
    emit actionChanged();

    if (!m_actionProc) {
        m_actionProc = new QProcess(this);
        m_actionProc->setProcessEnvironment(utf8Env());
        connect(m_actionProc, &QProcess::finished, this, &NetworkBackend::onActionFinished);
    }
    m_actionTimeoutTimer.start();
    m_actionProc->start(QStringLiteral("nmcli"), {QStringLiteral("device"), QStringLiteral("disconnect"), m_wifiDevice});
}

void NetworkBackend::forgetNetwork(const QString &ssid) {
    if (busy() || !m_knownProfileUuids.contains(ssid)) return;
    m_actionSsid = ssid;
    m_actionKind = QStringLiteral("forget");
    m_actionUsedPrompt = false;
    m_failureSsid.clear();
    m_failureReason.clear();
    emit actionChanged();

    if (!m_actionProc) {
        m_actionProc = new QProcess(this);
        m_actionProc->setProcessEnvironment(utf8Env());
        connect(m_actionProc, &QProcess::finished, this, &NetworkBackend::onActionFinished);
    }
    m_actionTimeoutTimer.start();
    m_actionProc->start(QStringLiteral("nmcli"),
                        {QStringLiteral("connection"), QStringLiteral("delete"), QStringLiteral("uuid"), m_knownProfileUuids.value(ssid)});
}

void NetworkBackend::onActionFinished(int exitCode, QProcess::ExitStatus exitStatus) {
    m_actionTimeoutTimer.stop();
    const QString errOut = QString::fromUtf8(m_actionProc->readAllStandardError()).trimmed();
    const QString doneKind = m_actionKind;
    const QString doneSsid = m_actionSsid;
    const bool usedPrompt = m_actionUsedPrompt;

    m_actionKind.clear();
    m_actionSsid.clear();
    m_actionUsedPrompt = false;

    if (exitStatus == QProcess::NormalExit && exitCode == 0) {
        if (doneKind == QStringLiteral("connect")) {
            m_passwordSsid.clear();
        }
        m_failureSsid.clear();
        m_failureReason.clear();
    } else {
        m_failureSsid = doneSsid;
        const QString lower = errOut.toLower();
        if (lower.contains(QStringLiteral("secrets")) || lower.contains(QStringLiteral("password")) || usedPrompt) {
            m_failureReason = QStringLiteral("密码不正确");
            m_passwordSsid = doneSsid;
        } else {
            m_failureReason = QStringLiteral("连接失败");
        }
    }

    emit actionChanged();
    refreshSummary();
    if (m_panelOpen) {
        readWifiList();
        pollDetails();
    }
}

void NetworkBackend::onActionTimeout() {
    if (m_actionKind.isEmpty()) return;
    if (m_actionProc && m_actionProc->state() != QProcess::NotRunning) {
        m_actionProc->kill();
    }
    m_failureSsid = m_actionSsid;
    if (m_actionKind == QStringLiteral("connect")) m_failureReason = QStringLiteral("连接超时");
    else if (m_actionKind == QStringLiteral("disconnect")) m_failureReason = QStringLiteral("断开连接超时");
    else m_failureReason = QStringLiteral("忘记网络超时");
    m_actionSsid.clear();
    m_actionKind.clear();
    m_actionUsedPrompt = false;
    emit actionChanged();
}

static int wifiLevel(int strength) {
    return qBound(0, qCeil(strength / 20.0) - 1, 4);
}

QString NetworkBackend::wifiIconFor(int strength) {
    static const QStringList icons = {
        QStringLiteral("󰤯"), QStringLiteral("󰤟"), QStringLiteral("󰤢"), QStringLiteral("󰤥"), QStringLiteral("󰤨")
    };
    return icons.at(wifiLevel(strength));
}

QString NetworkBackend::connectionIconFor(const QString &kind, int strength, const QString &connectivity) {
    const bool isRestricted = (connectivity == QStringLiteral("portal") || connectivity == QStringLiteral("limited"));
    if (kind == QStringLiteral("wifi")) return isRestricted ? QStringLiteral("󰤩") : wifiIconFor(strength);
    if (kind == QStringLiteral("ethernet")) return isRestricted ? QStringLiteral("󰈂") : QStringLiteral("󰈀");
    return QStringLiteral("󰤮");
}

void NetworkBackend::updateBarLine() {
    QString tooltip;
    if (hasCaptivePortal()) {
        tooltip = QStringLiteral("登录此网络");
    } else if (restricted()) {
        tooltip = QStringLiteral("互联网访问受限");
    } else if (m_kind == QStringLiteral("wifi")) {
        tooltip = m_connectedSsid.isEmpty() ? QStringLiteral("Wi-Fi") : m_connectedSsid;
        if (m_signalStrength >= 0) {
            tooltip += QStringLiteral(" (") + QString::number(m_signalStrength) + QStringLiteral("%)");
        }
        if (!m_summaryIp.isEmpty()) tooltip += QStringLiteral(" · ") + m_summaryIp;
    } else if (m_kind == QStringLiteral("ethernet")) {
        tooltip = QStringLiteral("以太网");
        if (!m_summaryIp.isEmpty()) tooltip += QStringLiteral(" · ") + m_summaryIp;
    } else {
        tooltip = QStringLiteral("已断开连接");
    }

    tooltip += m_wifiStationAvailable
        ? QStringLiteral("\n左键打开网络面板 · 右键开关 Wi-Fi")
        : QStringLiteral("\n左键打开网络面板");

    QStringList classes;
    if (restricted()) classes.append(QStringLiteral("urgent"));
    if (m_panelOpen) classes.append(QStringLiteral("active"));

    QString barIcon = m_icon;
    if (m_kind == QStringLiteral("wifi")) {
        barIcon = QStringLiteral("\uF1EB");
        classes.append(QStringLiteral("wifi"));
        classes.append(QStringLiteral("signal-%1").arg(wifiLevel(m_signalStrength)));
    }
    const QByteArray line = Ipc::makeBarLine(barIcon, tooltip, classes);
    if (line != m_barLine) {
        m_barLine = line;
        emit barLineChanged(m_barLine);
    }
}
