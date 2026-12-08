#include "audio_backend.h"
#include "ipc_common.h"

#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusInterface>
#include <QDBusReply>
#include <QDir>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QRegularExpression>
#include <QtMath>

namespace {

const char kSnapshotCmd[] =
    "pactl get-default-sink 2>/dev/null || true; "
    "printf '\\n__OMARCHY_SEP__\\n'; "
    "pactl get-default-source 2>/dev/null || true; "
    "printf '\\n__OMARCHY_SEP__\\n'; "
    "pactl -f json list sinks 2>/dev/null || echo '[]'; "
    "printf '\\n__OMARCHY_SEP__\\n'; "
    "pactl -f json list sources 2>/dev/null || echo '[]'; "
    "printf '\\n__OMARCHY_SEP__\\n'; "
    "pactl -f json list sink-inputs 2>/dev/null || echo '[]'";

} // namespace

AudioBackend::AudioBackend(QObject *parent)
    : QObject(parent) {
    m_debounceTimer.setSingleShot(true);
    m_debounceTimer.setInterval(40);
    connect(&m_debounceTimer, &QTimer::timeout, this, &AudioBackend::refresh);

    m_subRestartTimer.setSingleShot(true);
    m_subRestartTimer.setInterval(2000);
    connect(&m_subRestartTimer, &QTimer::timeout, this, &AudioBackend::startSubscribe);

    m_outVolTimer.setSingleShot(true);
    m_outVolTimer.setInterval(30);
    connect(&m_outVolTimer, &QTimer::timeout, this, &AudioBackend::flushOutputVolume);

    m_inVolTimer.setSingleShot(true);
    m_inVolTimer.setInterval(30);
    connect(&m_inVolTimer, &QTimer::timeout, this, &AudioBackend::flushInputVolume);

    m_streamVolTimer.setSingleShot(true);
    m_streamVolTimer.setInterval(30);
    connect(&m_streamVolTimer, &QTimer::timeout, this, &AudioBackend::flushStreamVolumes);

    updateBarLine();
    startSubscribe();
    refresh();
}

AudioBackend::~AudioBackend() {
    auto stopProc = [](QProcess *p) {
        if (p && p->state() != QProcess::NotRunning) {
            p->terminate();
            if (!p->waitForFinished(200)) p->kill();
        }
    };
    stopProc(m_subProc);
    stopProc(m_refreshProc);
}

QProcessEnvironment AudioBackend::utf8Env() {
    QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
    env.insert(QStringLiteral("LC_ALL"), QStringLiteral("C.UTF-8"));
    return env;
}

void AudioBackend::setPanelOpen(bool open) {
    if (m_panelOpen == open) return;
    m_panelOpen = open;
    updateBarLine();
    if (open) {
        refresh();
    }
}

void AudioBackend::startSubscribe() {
    if (m_subProc) {
        m_subProc->deleteLater();
        m_subProc = nullptr;
    }
    m_subProc = new QProcess(this);
    m_subProc->setProcessEnvironment(utf8Env());
    connect(m_subProc, &QProcess::readyReadStandardOutput, this, &AudioBackend::onSubscribeReadyRead);
    connect(m_subProc, &QProcess::finished, this, &AudioBackend::onSubscribeFinished);
    m_subProc->start(QStringLiteral("pactl"), {QStringLiteral("subscribe")});
}

void AudioBackend::onSubscribeReadyRead() {
    const QByteArray chunk = m_subProc->readAllStandardOutput();
    const QList<QByteArray> lines = chunk.split('\n');
    for (const QByteArray &line : lines) {
        if (line.contains("sink") || line.contains("source") || line.contains("server") || line.contains("card")) {
            scheduleRefresh();
            return;
        }
    }
}

void AudioBackend::onSubscribeFinished(int, QProcess::ExitStatus) {
    m_subRestartTimer.start();
}

void AudioBackend::scheduleRefresh() {
    m_debounceTimer.start();
}

void AudioBackend::refresh() {
    if (m_refreshProc && m_refreshProc->state() != QProcess::NotRunning) {
        m_refreshQueued = true;
        return;
    }
    if (!m_refreshProc) {
        m_refreshProc = new QProcess(this);
        m_refreshProc->setProcessEnvironment(utf8Env());
        connect(m_refreshProc, &QProcess::finished, this, &AudioBackend::onRefreshFinished);
    }
    m_refreshQueued = false;
    m_refreshProc->start(QStringLiteral("bash"), {QStringLiteral("-c"), QString::fromLatin1(kSnapshotCmd)});
}

void AudioBackend::onRefreshFinished(int, QProcess::ExitStatus) {
    const QByteArray raw = m_refreshProc->readAllStandardOutput();
    parseSnapshot(raw);
    if (m_refreshQueued) {
        m_refreshQueued = false;
        refresh();
    }
}

double AudioBackend::parseVolumeMap(const QJsonObject &volObj) {
    if (volObj.isEmpty()) return 0.0;
    double sum = 0.0;
    int count = 0;
    for (auto it = volObj.constBegin(); it != volObj.constEnd(); ++it) {
        const QJsonObject ch = it.value().toObject();
        if (ch.contains(QStringLiteral("value"))) {
            sum += ch.value(QStringLiteral("value")).toDouble() / 65536.0;
            ++count;
        }
    }
    if (count == 0) return 0.0;
    return qBound(0.0, sum / count, 1.5);
}

bool AudioBackend::checkPortsAvailable(const QJsonArray &ports) {
    if (ports.isEmpty()) return true;
    for (const QJsonValue &v : ports) {
        const QString avail = v.toObject().value(QStringLiteral("availability")).toString();
        if (avail != QStringLiteral("not available")) {
            return true;
        }
    }
    return false;
}

QString AudioBackend::friendlyDeviceLabel(const QString &text) {
    QString label = text.trimmed();
    label.remove(QRegularExpression(QStringLiteral("^sof-soundwire\\s+"), QRegularExpression::CaseInsensitiveOption));
    label.remove(QRegularExpression(QStringLiteral("^built-?in audio\\s+"), QRegularExpression::CaseInsensitiveOption));
    label.remove(QRegularExpression(QStringLiteral("\\s+Output$"), QRegularExpression::CaseInsensitiveOption));
    label.remove(QRegularExpression(QStringLiteral("\\s+Input$"), QRegularExpression::CaseInsensitiveOption));
    label.replace(QRegularExpression(QStringLiteral("\\bMicrophones\\b")), QStringLiteral("Microphone"));
    return label.trimmed();
}

bool AudioBackend::isHeadphoneProps(const QString &name, const QString &desc, const QJsonObject &props) {
    const QString blob = (name + QLatin1Char(' ') + desc + QLatin1Char(' ') +
                          props.value(QStringLiteral("device.icon-name")).toString() + QLatin1Char(' ') +
                          props.value(QStringLiteral("device.product.name")).toString() + QLatin1Char(' ') +
                          props.value(QStringLiteral("node.description")).toString() + QLatin1Char(' ') +
                          props.value(QStringLiteral("node.nick")).toString()).toLower();
    return blob.contains(QStringLiteral("headphone")) || blob.contains(QStringLiteral("headset")) ||
           blob.contains(QStringLiteral("earbud")) || blob.contains(QStringLiteral("earphone")) ||
           blob.contains(QStringLiteral("airpod"));
}

QString AudioBackend::sinkGlyphFor(const QString &name, const QString &desc, const QJsonObject &props) {
    if (isHeadphoneProps(name, desc, props)) return QStringLiteral("󰋋");
    const QString blob = (name + QLatin1Char(' ') + desc + QLatin1Char(' ') +
                          props.value(QStringLiteral("device.icon-name")).toString() + QLatin1Char(' ') +
                          props.value(QStringLiteral("device.product.name")).toString() + QLatin1Char(' ') +
                          props.value(QStringLiteral("node.nick")).toString()).toLower();
    if (blob.contains(QStringLiteral("bluetooth")) || blob.contains(QStringLiteral("bluez"))) return QStringLiteral("󰂯");
    if (blob.contains(QStringLiteral("hdmi")) || blob.contains(QStringLiteral("display"))) return QStringLiteral("󰍹");
    return QStringLiteral("󰓃");
}

QString AudioBackend::sourceGlyphFor(const QString &name, const QString &desc, const QJsonObject &props) {
    const QString blob = (name + QLatin1Char(' ') + desc + QLatin1Char(' ') +
                          props.value(QStringLiteral("device.icon-name")).toString()).toLower();
    if (blob.contains(QStringLiteral("headset"))) return QStringLiteral("󰋋");
    if (blob.contains(QStringLiteral("bluetooth")) || blob.contains(QStringLiteral("bluez"))) return QStringLiteral("󰂯");
    if (blob.contains(QStringLiteral("webcam")) || blob.contains(QStringLiteral("camera"))) return QStringLiteral("󰄀");
    return QStringLiteral("󰍬");
}

QString AudioBackend::outputMoodName(double volume, bool muted) {
    if (muted) return QStringLiteral("静音");
    const int p = qRound(volume * 100.0);
    if (p == 0) return QStringLiteral("寂静");
    if (p >= 100) return QStringLiteral("音乐厅");
    if (p >= 85) return QStringLiteral("派对模式");
    if (p >= 70) return QStringLiteral("开到最大");
    if (p >= 50) return QStringLiteral("平稳律动");
    if (p >= 30) return QStringLiteral("轻松聆听");
    if (p >= 15) return QStringLiteral("低语");
    return QStringLiteral("耳语");
}

QString AudioBackend::resolveEasyEffectsLink() const {
    QProcess pw;
    pw.setProcessEnvironment(utf8Env());
    pw.start(QStringLiteral("pw-link"), {QStringLiteral("-l")});
    if (pw.waitForFinished(400)) {
        const QString out = QString::fromUtf8(pw.readAllStandardOutput());
        QString src;
        for (const QString &line : out.split(QLatin1Char('\n'))) {
            if (!line.isEmpty() && !line.at(0).isSpace()) {
                src = line.trimmed();
            } else if (line.contains(QStringLiteral("|->")) && src.startsWith(QStringLiteral("ee_"))) {
                const int arrow = line.indexOf(QStringLiteral("|->"));
                const QString dst = line.mid(arrow + 3).trimmed();
                const int colon = dst.indexOf(QStringLiteral(":playback_"));
                if (colon > 0 && (dst.startsWith(QStringLiteral("alsa_output.")) || dst.startsWith(QStringLiteral("bluez_output.")))) {
                    return dst.left(colon);
                }
            }
        }
    }

    QString cfgHome = qEnvironmentVariable("XDG_CONFIG_HOME");
    if (cfgHome.isEmpty()) cfgHome = QDir::homePath() + QStringLiteral("/.config");
    QFile f(cfgHome + QStringLiteral("/easyeffects/db/easyeffectsrc"));
    if (f.open(QIODevice::ReadOnly | QIODevice::Text)) {
        while (!f.atEnd()) {
            const QString line = QString::fromUtf8(f.readLine()).trimmed();
            if (line.startsWith(QStringLiteral("outputDevice="))) {
                return line.mid(13).trimmed();
            }
        }
    }
    return {};
}

QList<AudioBackend::MprisInfo> AudioBackend::queryMprisPlayers() const {
    QList<MprisInfo> out;
    auto bus = QDBusConnection::sessionBus();
    if (!bus.isConnected() || !bus.interface()) return out;

    const QDBusReply<QStringList> namesReply = bus.interface()->registeredServiceNames();
    if (!namesReply.isValid()) return out;

    for (const QString &svc : namesReply.value()) {
        if (!svc.startsWith(QStringLiteral("org.mpris.MediaPlayer2."))) continue;
        QDBusInterface propIface(svc, QStringLiteral("/org/mpris/MediaPlayer2"),
                                 QStringLiteral("org.freedesktop.DBus.Properties"), bus);
        if (!propIface.isValid()) continue;
        propIface.setTimeout(150);

        QDBusReply<QVariant> idReply = propIface.call(QStringLiteral("Get"),
                                                      QStringLiteral("org.mpris.MediaPlayer2"),
                                                      QStringLiteral("Identity"));
        QString label = idReply.isValid() ? idReply.value().toString() : QString();
        if (label.isEmpty()) {
            QDBusReply<QVariant> deReply = propIface.call(QStringLiteral("Get"),
                                                          QStringLiteral("org.mpris.MediaPlayer2"),
                                                          QStringLiteral("DesktopEntry"));
            if (deReply.isValid()) label = deReply.value().toString();
        }
        if (label.compare(QStringLiteral("spotify"), Qt::CaseInsensitive) == 0) {
            label = QStringLiteral("Spotify");
        }

        QDBusReply<QVariant> statusReply = propIface.call(QStringLiteral("Get"),
                                                          QStringLiteral("org.mpris.MediaPlayer2.Player"),
                                                          QStringLiteral("PlaybackStatus"));
        QDBusReply<QVariant> canPlayReply = propIface.call(QStringLiteral("Get"),
                                                           QStringLiteral("org.mpris.MediaPlayer2.Player"),
                                                           QStringLiteral("CanPlay"));
        MprisInfo info;
        info.label = label;
        info.dbusName = svc;
        info.playing = statusReply.isValid() && statusReply.value().toString() == QStringLiteral("Playing");
        info.canPlay = !canPlayReply.isValid() || canPlayReply.value().toBool();
        if (!info.label.isEmpty()) {
            out.append(info);
        }
    }
    return out;
}

void AudioBackend::parseSnapshot(const QByteArray &raw) {
    const QList<QByteArray> parts = raw.split('\n');
    QList<QByteArray> sections;
    QByteArray cur;
    for (const QByteArray &line : parts) {
        if (line == "__OMARCHY_SEP__") {
            sections.append(cur.trimmed());
            cur.clear();
        } else {
            if (!cur.isEmpty()) cur.append('\n');
            cur.append(line);
        }
    }
    sections.append(cur.trimmed());
    if (sections.size() < 5) return;

    const QString defaultSink = QString::fromUtf8(sections[0]).trimmed();
    const QString defaultSource = QString::fromUtf8(sections[1]).trimmed();
    const QJsonArray sinksArr = QJsonDocument::fromJson(sections[2]).array();
    const QJsonArray sourcesArr = QJsonDocument::fromJson(sections[3]).array();
    const QJsonArray inputsArr = QJsonDocument::fromJson(sections[4]).array();

    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();

    // Parse sinks and locate default / DSP downstream
    QHash<int, QString> sinkIndexToName;
    QHash<QString, QJsonObject> sinkByName;
    QVariantList nextSinks;

    for (const QJsonValue &val : sinksArr) {
        const QJsonObject obj = val.toObject();
        const int idx = obj.value(QStringLiteral("index")).toInt(-1);
        const QString name = obj.value(QStringLiteral("name")).toString();
        if (name.isEmpty()) continue;
        sinkIndexToName.insert(idx, name);
        sinkByName.insert(name, obj);

        const bool isDefault = (name == defaultSink);
        if (!isDefault && !checkPortsAvailable(obj.value(QStringLiteral("ports")).toArray())) {
            continue;
        }
        if (name.startsWith(QStringLiteral("omarchy_speaker_tuning")) && !isDefault) {
            continue;
        }

        const QJsonObject props = obj.value(QStringLiteral("properties")).toObject();
        const QString desc = obj.value(QStringLiteral("description")).toString();
        QString label = friendlyDeviceLabel(props.value(QStringLiteral("node.nick")).toString());
        if (label.isEmpty()) label = friendlyDeviceLabel(desc);
        if (label.isEmpty()) label = friendlyDeviceLabel(props.value(QStringLiteral("node.description")).toString());
        if (label.isEmpty()) label = name;

        QVariantMap row;
        row.insert(QStringLiteral("id"), idx);
        row.insert(QStringLiteral("name"), name);
        row.insert(QStringLiteral("label"), label);
        row.insert(QStringLiteral("description"), desc);
        row.insert(QStringLiteral("glyph"), sinkGlyphFor(name, desc, props));
        row.insert(QStringLiteral("active"), isDefault);
        nextSinks.append(row);
    }

    // Disambiguate duplicate sink labels
    QHash<QString, int> labelCounts;
    for (const QVariant &v : nextSinks) {
        const QString l = v.toMap().value(QStringLiteral("label")).toString();
        labelCounts[l] = labelCounts.value(l, 0) + 1;
    }
    for (int i = 0; i < nextSinks.size(); ++i) {
        QVariantMap row = nextSinks[i].toMap();
        const QString l = row.value(QStringLiteral("label")).toString();
        if (labelCounts.value(l) > 1) {
            const QString desc = row.value(QStringLiteral("description")).toString();
            if (!desc.isEmpty() && desc != l) {
                row.insert(QStringLiteral("label"), l + QStringLiteral(" · ") + desc);
                nextSinks[i] = row;
            }
        }
    }

    // Resolve DSP volume sink (mirrors omarchy-audio-output-sink)
    QString volSink = defaultSink;
    if (!defaultSink.isEmpty() && !defaultSink.startsWith(QStringLiteral("alsa_output."))) {
        QString effectOut = defaultSink;
        if (effectOut.startsWith(QStringLiteral("effect_input."))) {
            effectOut.replace(0, 13, QStringLiteral("effect_output."));
        }
        int downstreamIdx = -1;
        int fallbackIdx = -1;
        for (const QJsonValue &val : inputsArr) {
            const QJsonObject obj = val.toObject();
            const int target = obj.value(QStringLiteral("sink")).toInt(-1);
            if (target < 0) continue;
            const QJsonObject props = obj.value(QStringLiteral("properties")).toObject();
            const QString nodeName = props.value(QStringLiteral("node.name")).toString();
            const QString appName = props.value(QStringLiteral("application.name")).toString();
            if (defaultSink == QStringLiteral("easyeffects_sink") && appName == QStringLiteral("EasyEffects")) {
                downstreamIdx = target;
                break;
            }
            if (nodeName == effectOut || (effectOut == defaultSink && nodeName.startsWith(defaultSink))) {
                downstreamIdx = target;
                break;
            }
            if (fallbackIdx < 0 && nodeName.startsWith(defaultSink)) {
                fallbackIdx = target;
            }
        }
        const int chosenIdx = downstreamIdx >= 0 ? downstreamIdx : fallbackIdx;
        if (chosenIdx >= 0 && sinkIndexToName.contains(chosenIdx)) {
            volSink = sinkIndexToName.value(chosenIdx);
        } else if (defaultSink == QStringLiteral("easyeffects_sink")) {
            const QString eeTarget = resolveEasyEffectsLink();
            if (!eeTarget.isEmpty() && sinkByName.contains(eeTarget)) {
                volSink = eeTarget;
            }
        }
    }

    m_defaultSinkName = defaultSink;
    m_volumeSinkName = volSink;

    const QJsonObject activeSinkObj = sinkByName.value(volSink, sinkByName.value(defaultSink));
    m_hasOutput = !activeSinkObj.isEmpty();
    if (m_hasOutput) {
        const bool pendingOut = m_outVolTimer.isActive() || (nowMs - m_lastOutWriteMs < 250);
        if (!pendingOut) {
            m_outputVolume = qBound(0.0, parseVolumeMap(activeSinkObj.value(QStringLiteral("volume")).toObject()), 1.0);
        }
        m_outputMuted = activeSinkObj.value(QStringLiteral("mute")).toBool(false);
        const QJsonObject props = activeSinkObj.value(QStringLiteral("properties")).toObject();
        const QString desc = activeSinkObj.value(QStringLiteral("description")).toString();
        m_outputIsHeadphone = isHeadphoneProps(volSink, desc, props);
        QString devLabel = friendlyDeviceLabel(props.value(QStringLiteral("node.nick")).toString());
        if (devLabel.isEmpty()) devLabel = friendlyDeviceLabel(desc);
        if (devLabel.isEmpty()) devLabel = volSink;
        m_outputDeviceLabel = devLabel;

        if (m_outputIsHeadphone) m_outputIcon = QStringLiteral("󰋋");
        else if (m_outputMuted) m_outputIcon = QStringLiteral("");
        else if (m_outputVolume >= 0.67) m_outputIcon = QStringLiteral("");
        else if (m_outputVolume >= 0.34) m_outputIcon = QStringLiteral("");
        else if (m_outputVolume > 0.0) m_outputIcon = QStringLiteral("");
        else m_outputIcon = QStringLiteral("");
    } else {
        m_outputVolume = 0.0;
        m_outputMuted = true;
        m_outputIsHeadphone = false;
        m_outputIcon = QStringLiteral("");
        m_outputDeviceLabel.clear();
    }

    // Parse sources (exclude .monitor)
    QHash<QString, QJsonObject> sourceByName;
    QVariantList nextSources;
    for (const QJsonValue &val : sourcesArr) {
        const QJsonObject obj = val.toObject();
        const int idx = obj.value(QStringLiteral("index")).toInt(-1);
        const QString name = obj.value(QStringLiteral("name")).toString();
        if (name.isEmpty()) continue;
        if (name.endsWith(QStringLiteral(".monitor"))) continue;
        if (name == QStringLiteral("quickshell") || name == QStringLiteral("quickshell-peak-monitor")) continue;

        const QJsonObject props = obj.value(QStringLiteral("properties")).toObject();
        if (props.value(QStringLiteral("device.class")).toString() == QStringLiteral("monitor")) continue;

        sourceByName.insert(name, obj);
        const bool isDefault = (name == defaultSource);
        if (!isDefault && !checkPortsAvailable(obj.value(QStringLiteral("ports")).toArray())) {
            continue;
        }

        const QString desc = obj.value(QStringLiteral("description")).toString();
        QString label = friendlyDeviceLabel(props.value(QStringLiteral("node.nick")).toString());
        if (label.isEmpty()) label = friendlyDeviceLabel(desc);
        if (label.isEmpty()) label = friendlyDeviceLabel(props.value(QStringLiteral("node.description")).toString());
        if (label.isEmpty()) label = name;

        QVariantMap row;
        row.insert(QStringLiteral("id"), idx);
        row.insert(QStringLiteral("name"), name);
        row.insert(QStringLiteral("label"), label);
        row.insert(QStringLiteral("glyph"), sourceGlyphFor(name, desc, props));
        row.insert(QStringLiteral("active"), isDefault);
        nextSources.append(row);
    }

    m_defaultSourceName = defaultSource;
    const QJsonObject activeSrcObj = sourceByName.value(defaultSource);
    m_hasInput = !activeSrcObj.isEmpty();
    if (m_hasInput) {
        const bool pendingIn = m_inVolTimer.isActive() || (nowMs - m_lastInWriteMs < 250);
        if (!pendingIn) {
            m_inputVolume = qBound(0.0, parseVolumeMap(activeSrcObj.value(QStringLiteral("volume")).toObject()), 1.0);
        }
        m_inputMuted = activeSrcObj.value(QStringLiteral("mute")).toBool(false);
    } else {
        m_inputVolume = 0.0;
        m_inputMuted = false;
    }

    // Parse per-app playback streams (only query MPRIS when panel is open)
    QList<MprisInfo> mpris;
    if (m_panelOpen && !inputsArr.isEmpty()) {
        mpris = queryMprisPlayers();
    }

    QStringList nonGenericStreamLabels;
    struct RawStream {
        int id = -1;
        QString rawLabel;
        double volume = 0.0;
        bool muted = false;
    };
    QList<RawStream> rawStreams;

    for (const QJsonValue &val : inputsArr) {
        const QJsonObject obj = val.toObject();
        const int id = obj.value(QStringLiteral("index")).toInt(-1);
        const QJsonObject props = obj.value(QStringLiteral("properties")).toObject();
        const QString nodeName = props.value(QStringLiteral("node.name")).toString();
        if (nodeName.startsWith(QStringLiteral("omarchy_speaker_tuning"))) continue;
        if (nodeName == QStringLiteral("quickshell") || nodeName == QStringLiteral("quickshell-peak-monitor")) continue;

        QString rawLabel = props.value(QStringLiteral("application.name")).toString();
        if (rawLabel.isEmpty()) rawLabel = props.value(QStringLiteral("media.name")).toString();
        if (rawLabel.isEmpty()) rawLabel = nodeName;

        const QString lower = rawLabel.trimmed().toLower();
        if (lower != QStringLiteral("audio-src") && !lower.isEmpty()) {
            nonGenericStreamLabels.append(lower);
        }

        double vol = parseVolumeMap(obj.value(QStringLiteral("volume")).toObject());
        if (m_pendingStreamVols.contains(id) || (nowMs - m_lastStreamWriteMs.value(id, 0) < 250)) {
            for (const QVariant &oldV : m_streams) {
                const QVariantMap oldMap = oldV.toMap();
                if (oldMap.value(QStringLiteral("id")).toInt() == id) {
                    vol = oldMap.value(QStringLiteral("volume")).toDouble();
                    break;
                }
            }
        }

        RawStream rs;
        rs.id = id;
        rs.rawLabel = rawLabel;
        rs.volume = vol;
        rs.muted = obj.value(QStringLiteral("mute")).toBool(false);
        rawStreams.append(rs);
    }

    QString activeMprisLabel;
    for (const MprisInfo &p : mpris) {
        if (p.playing && !p.dbusName.contains(QStringLiteral("playerctld"), Qt::CaseInsensitive)) {
            activeMprisLabel = p.label;
            break;
        }
    }

    QVariantList nextStreams;
    for (const RawStream &rs : rawStreams) {
        QString displayLabel = rs.rawLabel.trimmed();
        const QString lower = displayLabel.toLower();
        if (lower == QStringLiteral("spotify")) displayLabel = QStringLiteral("Spotify");

        if (lower == QStringLiteral("audio-src")) {
            QStringList candidates;
            for (const MprisInfo &p : mpris) {
                if (!p.playing && !p.canPlay) continue;
                const QString pLower = p.label.toLower();
                bool represented = false;
                for (const QString &other : nonGenericStreamLabels) {
                    if (other == pLower || other.contains(pLower) || pLower.contains(other)) {
                        represented = true;
                        break;
                    }
                }
                if (!represented) candidates.append(p.label);
            }
            if (candidates.size() == 1) {
                displayLabel = candidates.first();
            }
        } else if (!displayLabel.isEmpty()) {
            for (const MprisInfo &p : mpris) {
                if (!p.playing && !p.canPlay) continue;
                const QString pLower = p.label.toLower();
                if (lower == pLower || lower.contains(pLower) || pLower.contains(lower)) {
                    displayLabel = p.label;
                    break;
                }
            }
        }

        if (displayLabel.isEmpty()) displayLabel = QStringLiteral("音频流");

        const bool isActive = !activeMprisLabel.isEmpty() &&
                              (displayLabel.compare(activeMprisLabel, Qt::CaseInsensitive) == 0 ||
                               displayLabel.contains(activeMprisLabel, Qt::CaseInsensitive));

        QVariantMap row;
        row.insert(QStringLiteral("id"), rs.id);
        row.insert(QStringLiteral("label"), displayLabel);
        row.insert(QStringLiteral("volume"), rs.volume);
        row.insert(QStringLiteral("muted"), rs.muted);
        row.insert(QStringLiteral("active"), isActive);
        nextStreams.append(row);
    }

    m_sinks = nextSinks;
    m_sources = nextSources;
    m_streams = nextStreams;

    emit audioChanged();
    updateBarLine();
}

void AudioBackend::updateBarLine() {
    const int pct = qRound(m_outputVolume * 100.0);
    const QString mood = outputMoodName(m_outputVolume, m_outputMuted);
    QString tooltip = m_hasOutput
        ? (m_outputDeviceLabel + QStringLiteral(" · ") + mood + QStringLiteral(" (") + QString::number(pct) + QStringLiteral("%)"))
        : QStringLiteral("无可用音频输出");
    tooltip += QStringLiteral("\n左键打开音频面板 · 右键静音 · 滚轮调节音量");

    QStringList classes;
    if (m_outputMuted) classes.append(QStringLiteral("muted"));
    if (m_panelOpen) classes.append(QStringLiteral("active"));

    const QByteArray line = Ipc::makeBarLine(m_outputIcon, tooltip, classes);
    if (line != m_barLine) {
        m_barLine = line;
        emit barLineChanged(m_barLine);
    }
}

void AudioBackend::setOutputVolume(double v) {
    if (!m_hasOutput) return;
    const double clamped = qBound(0.0, v, 1.0);
    m_outputVolume = clamped;
    if (!m_outputIsHeadphone) {
        if (m_outputMuted) m_outputIcon = QStringLiteral("");
        else if (clamped >= 0.67) m_outputIcon = QStringLiteral("");
        else if (clamped >= 0.34) m_outputIcon = QStringLiteral("");
        else if (clamped > 0.0) m_outputIcon = QStringLiteral("");
        else m_outputIcon = QStringLiteral("");
    }
    emit audioChanged();
    updateBarLine();

    m_pendingOutVol = clamped;
    m_outVolTimer.start();
}

void AudioBackend::stepOutputVolume(double delta) {
    setOutputVolume(m_outputVolume + delta);
}

void AudioBackend::flushOutputVolume() {
    if (m_pendingOutVol < 0.0) return;
    const QString sink = m_volumeSinkName.isEmpty() ? m_defaultSinkName : m_volumeSinkName;
    if (sink.isEmpty()) return;
    const int pct = qRound(m_pendingOutVol * 100.0);
    m_pendingOutVol = -1.0;
    m_lastOutWriteMs = QDateTime::currentMSecsSinceEpoch();
    QProcess::startDetached(QStringLiteral("pactl"),
                            {QStringLiteral("set-sink-volume"), sink, QString::number(pct) + QStringLiteral("%")});
}

void AudioBackend::toggleOutputMute() {
    const QString sink = m_volumeSinkName.isEmpty() ? m_defaultSinkName : m_volumeSinkName;
    if (sink.isEmpty()) return;
    m_outputMuted = !m_outputMuted;
    emit audioChanged();
    updateBarLine();
    QProcess::startDetached(QStringLiteral("pactl"),
                            {QStringLiteral("set-sink-mute"), sink, QStringLiteral("toggle")});
}

void AudioBackend::setInputVolume(double v) {
    if (!m_hasInput) return;
    const double clamped = qBound(0.0, v, 1.0);
    m_inputVolume = clamped;
    emit audioChanged();

    m_pendingInVol = clamped;
    m_inVolTimer.start();
}

void AudioBackend::flushInputVolume() {
    if (m_pendingInVol < 0.0 || m_defaultSourceName.isEmpty()) return;
    const int pct = qRound(m_pendingInVol * 100.0);
    m_pendingInVol = -1.0;
    m_lastInWriteMs = QDateTime::currentMSecsSinceEpoch();
    QProcess::startDetached(QStringLiteral("pactl"),
                            {QStringLiteral("set-source-volume"), m_defaultSourceName, QString::number(pct) + QStringLiteral("%")});
}

void AudioBackend::toggleInputMute() {
    if (m_defaultSourceName.isEmpty()) return;
    m_inputMuted = !m_inputMuted;
    emit audioChanged();
    QProcess::startDetached(QStringLiteral("pactl"),
                            {QStringLiteral("set-source-mute"), m_defaultSourceName, QStringLiteral("toggle")});
}

void AudioBackend::toggleAllMuted() {
    const bool mute = anyAudible();
    const QString val = mute ? QStringLiteral("1") : QStringLiteral("0");
    if (m_hasOutput) {
        const QString sink = m_volumeSinkName.isEmpty() ? m_defaultSinkName : m_volumeSinkName;
        if (!sink.isEmpty()) {
            m_outputMuted = mute;
            QProcess::startDetached(QStringLiteral("pactl"), {QStringLiteral("set-sink-mute"), sink, val});
        }
    }
    if (m_hasInput && !m_defaultSourceName.isEmpty()) {
        m_inputMuted = mute;
        QProcess::startDetached(QStringLiteral("pactl"), {QStringLiteral("set-source-mute"), m_defaultSourceName, val});
    }
    emit audioChanged();
    updateBarLine();
}

void AudioBackend::setDefaultSink(const QString &sinkName) {
    if (sinkName.isEmpty()) return;
    const QString script = QStringLiteral(
        "sink=\"$1\"; "
        "pactl set-default-sink \"$sink\" 2>/dev/null || true; "
        "LC_ALL=C.UTF-8 pactl list sink-inputs 2>/dev/null | awk '"
        "  /^Sink Input #/ { id = substr($3, 2) } "
        "  /application\\.name = / { "
        "    app = $0; sub(/.*application\\.name = \"/, \"\", app); sub(/\"$/, \"\", app); "
        "    if (app != \"EasyEffects\") print id "
        "  }' | while read -r input; do "
        "  [ -n \"$input\" ] && pactl move-sink-input \"$input\" \"$sink\" 2>/dev/null || true; "
        "done");
    auto *proc = new QProcess(this);
    proc->setProcessEnvironment(utf8Env());
    connect(proc, &QProcess::finished, this, [this, proc](int, QProcess::ExitStatus) {
        proc->deleteLater();
        refresh();
    });
    proc->start(QStringLiteral("bash"), {QStringLiteral("-c"), script, QStringLiteral("set-sink"), sinkName});
}

void AudioBackend::setDefaultSource(const QString &sourceName) {
    if (sourceName.isEmpty()) return;
    const QString script = QStringLiteral(
        "src=\"$1\"; "
        "pactl set-default-source \"$src\" 2>/dev/null || true; "
        "LC_ALL=C.UTF-8 pactl list source-outputs 2>/dev/null | awk '"
        "  /^Source Output #/ { if (id != \"\" && !filter) print id; id = substr($3, 2); filter = 0 } "
        "  /^[[:space:]]*node\\.link-group = / { filter = 1 } "
        "  END { if (id != \"\" && !filter) print id }' | while read -r output; do "
        "  [ -n \"$output\" ] && pactl move-source-output \"$output\" \"$src\" 2>/dev/null || true; "
        "done");
    auto *proc = new QProcess(this);
    proc->setProcessEnvironment(utf8Env());
    connect(proc, &QProcess::finished, this, [this, proc](int, QProcess::ExitStatus) {
        proc->deleteLater();
        refresh();
    });
    proc->start(QStringLiteral("bash"), {QStringLiteral("-c"), script, QStringLiteral("set-source"), sourceName});
}

void AudioBackend::setStreamVolume(int id, double v) {
    const double clamped = qBound(0.0, v, 1.5);
    for (int i = 0; i < m_streams.size(); ++i) {
        QVariantMap row = m_streams[i].toMap();
        if (row.value(QStringLiteral("id")).toInt() == id) {
            row.insert(QStringLiteral("volume"), clamped);
            m_streams[i] = row;
            break;
        }
    }
    emit audioChanged();

    m_pendingStreamVols.insert(id, clamped);
    m_streamVolTimer.start();
}

void AudioBackend::flushStreamVolumes() {
    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();
    for (auto it = m_pendingStreamVols.constBegin(); it != m_pendingStreamVols.constEnd(); ++it) {
        const int id = it.key();
        const int pct = qRound(it.value() * 100.0);
        m_lastStreamWriteMs.insert(id, nowMs);
        QProcess::startDetached(QStringLiteral("pactl"),
                                {QStringLiteral("set-sink-input-volume"), QString::number(id), QString::number(pct) + QStringLiteral("%")});
    }
    m_pendingStreamVols.clear();
}

void AudioBackend::toggleStreamMute(int id) {
    for (int i = 0; i < m_streams.size(); ++i) {
        QVariantMap row = m_streams[i].toMap();
        if (row.value(QStringLiteral("id")).toInt() == id) {
            row.insert(QStringLiteral("muted"), !row.value(QStringLiteral("muted")).toBool());
            m_streams[i] = row;
            break;
        }
    }
    emit audioChanged();
    QProcess::startDetached(QStringLiteral("pactl"),
                            {QStringLiteral("set-sink-input-mute"), QString::number(id), QStringLiteral("toggle")});
}
