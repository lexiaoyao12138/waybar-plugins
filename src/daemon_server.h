#pragma once

#include <QByteArray>
#include <QHash>
#include <QList>
#include <QLocalServer>
#include <QLocalSocket>
#include <QObject>
#include <QQuickWindow>
#include <QTimer>

class AudioBackend;
class AntigravityBackend;
class CodexBackend;
class NetworkBackend;
class ShellBridge;
class WeatherBackend;
class QuotaPopup;

class DaemonServer : public QObject {
    Q_OBJECT

public:
    DaemonServer(ShellBridge *bridge,
                 AudioBackend *audio,
                 NetworkBackend *network,
                 WeatherBackend *weather,
                 CodexBackend *codex,
                 AntigravityBackend *antigravity,
                 QuotaPopup *quotaPopup,
                 QQuickWindow *window,
                 QObject *parent = nullptr);

    bool start();

private slots:
    void onNewConnection();
    void onSocketReadyRead();
    void onSocketDisconnected();
    void onActivePanelChanged();
    void onFocusSettleTimeout();
    void onHideTimeout();
    void broadcastModule(const QString &module, const QByteArray &line);

private:
    void setupLayerShell();
    void updatePanelGeometry();
    void handleMessage(QLocalSocket *sock, const QByteArray &line);
    void handleCommand(const QString &action, const QString &arg);

    ShellBridge *m_bridge = nullptr;
    AudioBackend *m_audio = nullptr;
    NetworkBackend *m_network = nullptr;
    WeatherBackend *m_weather = nullptr;
    CodexBackend *m_codex = nullptr;
    AntigravityBackend *m_antigravity = nullptr;
    QuotaPopup *m_quotaPopup = nullptr;
    QQuickWindow *m_window = nullptr;

    QLocalServer m_server;
    QHash<QLocalSocket *, QByteArray> m_readBuffers;
    QHash<QString, QList<QLocalSocket *>> m_watchers;

    QTimer m_focusSettleTimer;
    QTimer m_hideTimer;
};
