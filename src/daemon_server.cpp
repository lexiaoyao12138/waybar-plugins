#include "daemon_server.h"
#include "audio_backend.h"
#include "antigravity_backend.h"
#include "codex_backend.h"
#include "ipc_common.h"
#include "network_backend.h"
#include "shell_bridge.h"
#include "weather_backend.h"
#include "quota_popup.h"

#include <LayerShellQt/Window>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMargins>
#include <QRegion>

DaemonServer::DaemonServer(ShellBridge *bridge,
                           AudioBackend *audio,
                           NetworkBackend *network,
                           WeatherBackend *weather,
                           CodexBackend *codex,
                           AntigravityBackend *antigravity,
                           QuotaPopup *quotaPopup,
                           QQuickWindow *window,
                           QObject *parent)
    : QObject(parent)
    , m_bridge(bridge)
    , m_audio(audio)
    , m_network(network)
    , m_weather(weather)
    , m_codex(codex)
    , m_antigravity(antigravity)
    , m_quotaPopup(quotaPopup)
    , m_window(window) {
    setupLayerShell();

    m_focusSettleTimer.setSingleShot(true);
    m_focusSettleTimer.setInterval(75);
    connect(&m_focusSettleTimer, &QTimer::timeout, this, &DaemonServer::onFocusSettleTimeout);

    m_hideTimer.setSingleShot(true);
    connect(&m_hideTimer, &QTimer::timeout, this, &DaemonServer::onHideTimeout);

    connect(m_bridge, &ShellBridge::activePanelChanged, this, &DaemonServer::onActivePanelChanged);
    connect(m_bridge, &ShellBridge::barHeightChanged, this, &DaemonServer::updatePanelGeometry);
    connect(m_window, &QWindow::widthChanged, this, &DaemonServer::updatePanelGeometry);
    connect(m_window, &QWindow::heightChanged, this, &DaemonServer::updatePanelGeometry);

    connect(m_bridge, &ShellBridge::clockBarLineChanged, this, [this](const QByteArray &line) {
        broadcastModule(QStringLiteral("clock"), line);
    });
    connect(m_audio, &AudioBackend::barLineChanged, this, [this](const QByteArray &line) {
        broadcastModule(QStringLiteral("audio"), line);
    });
    connect(m_network, &NetworkBackend::barLineChanged, this, [this](const QByteArray &line) {
        broadcastModule(QStringLiteral("network"), line);
    });
    connect(m_weather, &WeatherBackend::barLineChanged, this, [this](const QByteArray &line) {
        broadcastModule(QStringLiteral("weather"), line);
    });
    connect(m_codex, &CodexBackend::barLineChanged, this, [this](const QByteArray &line) {
        broadcastModule(QStringLiteral("codex"), line);
    });
    connect(m_antigravity, &AntigravityBackend::barLineChanged, this, [this](const QString &family, const QByteArray &line) {
        broadcastModule(QStringLiteral("antigravity-") + family, line);
    });
}

void DaemonServer::setupLayerShell() {
    if (!m_window) return;
    auto *ls = LayerShellQt::Window::get(m_window);
    if (!ls) return;

    ls->setScope(QStringLiteral("omarchy-waybar-panel"));
    ls->setLayer(LayerShellQt::Window::LayerOverlay);
    ls->setAnchors(LayerShellQt::Window::Anchors(
        LayerShellQt::Window::AnchorTop |
        LayerShellQt::Window::AnchorBottom |
        LayerShellQt::Window::AnchorLeft |
        LayerShellQt::Window::AnchorRight));
    ls->setExclusiveZone(-1);
    updatePanelGeometry();
    ls->setWantsToBeOnActiveScreen(true);
    ls->setActivateOnShow(true);
    ls->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityNone);
}

void DaemonServer::updatePanelGeometry() {
    if (!m_window) return;
    const int top = m_window->property("panelTopPadding").toInt();
    if (auto *layer = LayerShellQt::Window::get(m_window))
        layer->setMargins(QMargins(0, qMax(0, m_bridge->barHeight() - top), 0, 0));
    m_window->setMask(QRegion(0, top, m_window->width(), qMax(0, m_window->height() - top)));
}

bool DaemonServer::start() {
    const QString sockPath = Ipc::socketPath();
    QLocalServer::removeServer(sockPath);
    connect(&m_server, &QLocalServer::newConnection, this, &DaemonServer::onNewConnection);
    return m_server.listen(sockPath);
}

void DaemonServer::onNewConnection() {
    while (QLocalSocket *sock = m_server.nextPendingConnection()) {
        m_readBuffers.insert(sock, QByteArray());
        connect(sock, &QLocalSocket::readyRead, this, &DaemonServer::onSocketReadyRead);
        connect(sock, &QLocalSocket::disconnected, this, &DaemonServer::onSocketDisconnected);
    }
}

void DaemonServer::onSocketReadyRead() {
    auto *sock = qobject_cast<QLocalSocket *>(sender());
    if (!sock) return;

    QByteArray &buf = m_readBuffers[sock];
    buf.append(sock->readAll());

    int nl = -1;
    while ((nl = buf.indexOf('\n')) >= 0) {
        const QByteArray line = buf.left(nl).trimmed();
        buf.remove(0, nl + 1);
        if (!line.isEmpty()) {
            handleMessage(sock, line);
        }
    }
}

void DaemonServer::onSocketDisconnected() {
    auto *sock = qobject_cast<QLocalSocket *>(sender());
    if (!sock) return;
    m_readBuffers.remove(sock);
    for (auto it = m_watchers.begin(); it != m_watchers.end(); ++it) {
        it.value().removeAll(sock);
    }
    sock->deleteLater();
}

void DaemonServer::handleMessage(QLocalSocket *sock, const QByteArray &line) {
    const QJsonDocument doc = QJsonDocument::fromJson(line);
    if (!doc.isObject()) return;

    const QJsonObject obj = doc.object();
    const QString op = obj.value(QStringLiteral("op")).toString();
    if (op == QStringLiteral("watch")) {
        const QString mod = obj.value(QStringLiteral("module")).toString();
        if (mod != QStringLiteral("clock") && mod != QStringLiteral("audio") && mod != QStringLiteral("network") && mod != QStringLiteral("weather") && mod != QStringLiteral("codex") && mod != QStringLiteral("antigravity-gemini") && mod != QStringLiteral("antigravity-claude")) {
            sock->close();
            return;
        }
        auto &list = m_watchers[mod];
        if (!list.contains(sock)) list.append(sock);

        QByteArray current;
        if (mod == QStringLiteral("clock")) current = m_bridge->currentClockBarLine();
        else if (mod == QStringLiteral("audio")) current = m_audio->currentBarLine();
        else if (mod == QStringLiteral("network")) current = m_network->currentBarLine();
        else if (mod == QStringLiteral("weather")) current = m_weather->currentBarLine();
        else if (mod == QStringLiteral("codex")) current = m_codex->currentBarLine();
        else if (mod == QStringLiteral("antigravity-gemini")) current = m_antigravity->currentBarLine(QStringLiteral("gemini"));
        else if (mod == QStringLiteral("antigravity-claude")) current = m_antigravity->currentBarLine(QStringLiteral("claude"));
        if (!current.isEmpty()) {
            sock->write(current);
            sock->flush();
        }
    } else if (op == QStringLiteral("cmd")) {
        const QString action = obj.value(QStringLiteral("action")).toString();
        const QString arg = obj.value(QStringLiteral("arg")).toString();
        handleCommand(action, arg);
        sock->write("{\"ok\":true}\n");
        sock->flush();
        sock->disconnectFromServer();
    }
}

void DaemonServer::handleCommand(const QString &action, const QString &arg) {
    if (action == QStringLiteral("quota-toggle")) {
        m_quotaPopup->toggle(arg);
    } else if (action == QStringLiteral("toggle")) {
        m_bridge->togglePanel(arg);
    } else if (action == QStringLiteral("open")) {
        m_bridge->openPanel(arg);
    } else if (action == QStringLiteral("close")) {
        m_quotaPopup->close();
        m_bridge->closePanel();
    } else if (action == QStringLiteral("clock-cycle-format")) {
        m_bridge->cycleClockFormat();
    } else if (action == QStringLiteral("clock-timezone")) {
        m_bridge->openTimezonePicker();
    } else if (action == QStringLiteral("audio-mute-all")) {
        m_audio->toggleAllMuted();
    } else if (action == QStringLiteral("audio-volume-step")) {
        bool ok = false;
        const double delta = arg.toDouble(&ok);
        m_audio->stepOutputVolume(ok ? delta : 0.05);
    } else if (action == QStringLiteral("network-toggle-wifi")) {
        m_network->toggleWifi();
    } else if (action == QStringLiteral("antigravity-refresh")) {
        m_antigravity->refresh();
    } else if (action == QStringLiteral("codex-refresh")) {
        m_codex->refresh();
    } else if (action == QStringLiteral("weather-refresh")) {
        m_weather->refresh();
    } else if (action == QStringLiteral("weather-status")) {
        m_weather->notifyStatus();
    }
}

void DaemonServer::broadcastModule(const QString &module, const QByteArray &line) {
    if (line.isEmpty()) return;
    const QList<QLocalSocket *> list = m_watchers.value(module);
    for (QLocalSocket *sock : list) {
        if (sock && sock->state() == QLocalSocket::ConnectedState) {
            sock->write(line);
            sock->flush();
        }
    }
}

void DaemonServer::onActivePanelChanged() {
    const QString active = m_bridge->activePanel();
    m_audio->setPanelOpen(active == QStringLiteral("audio"));
    m_network->setPanelOpen(active == QStringLiteral("network"));
    m_weather->setPanelOpen(active == QStringLiteral("weather"));

    if (!m_window) return;
    auto *ls = LayerShellQt::Window::get(m_window);

    if (!active.isEmpty()) {
        m_hideTimer.stop();
        updatePanelGeometry();
        if (ls) {
            ls->setActivateOnShow(true);
            ls->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityExclusive);
        }
        if (!m_window->isVisible()) {
            m_window->show();
        }
        m_window->requestActivate();
        m_focusSettleTimer.start();
    } else {
        m_focusSettleTimer.stop();
        if (ls) {
            ls->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityNone);
        }
        m_hideTimer.start(m_window->property("closeAnimationDuration").toInt() + 10);
    }
}

void DaemonServer::onFocusSettleTimeout() {
    if (m_bridge->activePanel().isEmpty() || !m_window) return;
    if (auto *ls = LayerShellQt::Window::get(m_window)) {
        ls->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityOnDemand);
    }
}

void DaemonServer::onHideTimeout() {
    if (!m_bridge->activePanel().isEmpty() || !m_window) return;
    m_window->hide();
}
