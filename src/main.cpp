#include "audio_backend.h"
#include "codex_backend.h"
#include "codex_image.h"
#include "daemon_server.h"
#include "ipc_common.h"
#include "network_backend.h"
#include "shell_bridge.h"
#include "weather_backend.h"

#include <QCoreApplication>
#include <QDateTime>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocalSocket>
#include <QLockFile>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QThread>
#include <QTimer>
#include <QUrl>

#include <cstdio>

namespace {

int runWatchMode(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    if (argc < 3) {
        std::fprintf(stderr, "Usage: omarchy-waybar watch <clock|audio|network|weather|codex>\n");
        return 2;
    }
    const QString module = QString::fromUtf8(argv[2]);
    if (module != QStringLiteral("clock") && module != QStringLiteral("audio") && module != QStringLiteral("network") && module != QStringLiteral("weather") && module != QStringLiteral("codex")) {
        std::fprintf(stderr, "Unknown module: %s\n", qPrintable(module));
        return 2;
    }

    auto *sock = new QLocalSocket(&app);
    QByteArray buffer;
    qint64 lastSpawnMs = 0;

    auto connectToDaemon = [&]() {
        if (sock->state() != QLocalSocket::UnconnectedState) return;
        sock->connectToServer(Ipc::socketPath());
    };

    QObject::connect(sock, &QLocalSocket::connected, &app, [sock, module]() {
        QJsonObject req;
        req.insert(QStringLiteral("op"), QStringLiteral("watch"));
        req.insert(QStringLiteral("module"), module);
        QByteArray msg = QJsonDocument(req).toJson(QJsonDocument::Compact);
        msg.append('\n');
        sock->write(msg);
        sock->flush();
    });

    QObject::connect(sock, &QLocalSocket::readyRead, &app, [sock, &buffer]() {
        buffer.append(sock->readAll());
        int nl = -1;
        while ((nl = buffer.indexOf('\n')) >= 0) {
            const QByteArray line = buffer.left(nl).trimmed();
            buffer.remove(0, nl + 1);
            if (!line.isEmpty()) {
                std::fwrite(line.constData(), 1, static_cast<size_t>(line.size()), stdout);
                std::fputc('\n', stdout);
                std::fflush(stdout);
            }
        }
    });

    QObject::connect(sock, &QLocalSocket::disconnected, &app, [&buffer]() {
        buffer.clear();
    });

    // Wait briefly for systemd/existing daemon before spawning a fallback daemon
    bool sawError = false;
    QObject::connect(sock, &QLocalSocket::errorOccurred, &app, [&lastSpawnMs, &sawError](QLocalSocket::LocalSocketError) {
        const qint64 now = QDateTime::currentMSecsSinceEpoch();
        if (!sawError) {
            sawError = true;
            lastSpawnMs = now;
            return;
        }
        if (now - lastSpawnMs > 3000) {
            lastSpawnMs = now;
            QProcess::startDetached(QCoreApplication::applicationFilePath(), {QStringLiteral("daemon")});
        }
    });

    QTimer retryTimer(&app);
    retryTimer.setInterval(300);
    QObject::connect(&retryTimer, &QTimer::timeout, &app, connectToDaemon);
    retryTimer.start();
    connectToDaemon();

    return app.exec();
}

int runCmdMode(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    if (argc < 3) {
        std::fprintf(stderr, "Usage: omarchy-waybar cmd <action> [arg]\n");
        return 2;
    }
    const QString action = QString::fromUtf8(argv[2]);
    const QString arg = argc >= 4 ? QString::fromUtf8(argv[3]) : QString();

    QLocalSocket sock;
    bool spawned = false;
    for (int attempt = 0; attempt < 25; ++attempt) {
        sock.connectToServer(Ipc::socketPath());
        if (sock.waitForConnected(100)) {
            break;
        }
        if (!spawned) {
            spawned = true;
            QProcess::startDetached(QCoreApplication::applicationFilePath(), {QStringLiteral("daemon")});
        }
        QThread::msleep(100);
    }

    if (sock.state() != QLocalSocket::ConnectedState) {
        std::fprintf(stderr, "Failed to connect to omarchy-waybar daemon.\n");
        return 1;
    }

    QJsonObject req;
    req.insert(QStringLiteral("op"), QStringLiteral("cmd"));
    req.insert(QStringLiteral("action"), action);
    if (!arg.isEmpty()) req.insert(QStringLiteral("arg"), arg);

    QByteArray msg = QJsonDocument(req).toJson(QJsonDocument::Compact);
    msg.append('\n');
    sock.write(msg);
    sock.flush();
    sock.waitForBytesWritten(500);
    sock.waitForReadyRead(500);
    sock.disconnectFromServer();
    return 0;
}

int runDaemonMode(int argc, char **argv) {
    QQuickStyle::setStyle(QStringLiteral("Basic"));
    QGuiApplication app(argc, argv);
    app.setApplicationName(QStringLiteral("omarchy-waybar"));
    app.setQuitOnLastWindowClosed(false);

    // Single-instance lock so concurrent watch/cmd spawns never race on the socket.
    QLockFile lockFile(Ipc::socketPath() + QStringLiteral(".lock"));
    lockFile.setStaleLockTime(0);
    if (!lockFile.tryLock(50)) {
        return 0;
    }

    {
        QLocalSocket probe;
        probe.connectToServer(Ipc::socketPath());
        if (probe.waitForConnected(100)) {
            std::fprintf(stderr, "omarchy-waybar daemon is already running.\n");
            return 0;
        }
    }

    ShellBridge bridge;
    AudioBackend audio;
    NetworkBackend network;
    WeatherBackend weather;
    CodexBackend codex;

    const QString dataDir = ShellBridge::resolveDataDir();
    const QString qmlRoot = dataDir + QStringLiteral("/qml");

    QQmlApplicationEngine engine;
    engine.addImportPath(qmlRoot);
    engine.rootContext()->setContextProperty(QStringLiteral("ShellBridge"), &bridge);
    engine.rootContext()->setContextProperty(QStringLiteral("AudioBackend"), &audio);
    engine.rootContext()->setContextProperty(QStringLiteral("NetworkBackend"), &network);
    engine.rootContext()->setContextProperty(QStringLiteral("WeatherBackend"), &weather);

    const QUrl mainUrl = QUrl::fromLocalFile(qmlRoot + QStringLiteral("/Main.qml"));
    engine.load(mainUrl);
    if (engine.rootObjects().isEmpty()) {
        std::fprintf(stderr, "Failed to load %s\n", qPrintable(mainUrl.toString()));
        return 1;
    }

    auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
    if (!window) {
        std::fprintf(stderr, "Root QML object is not a QQuickWindow.\n");
        return 1;
    }

    DaemonServer server(&bridge, &audio, &network, &weather, &codex, window);
    if (!server.start()) {
        std::fprintf(stderr, "Failed to listen on %s\n", qPrintable(Ipc::socketPath()));
        return 1;
    }

    return app.exec();
}

} // namespace

int main(int argc, char **argv) {
    if (argc >= 2) {
        const QString mode = QString::fromUtf8(argv[1]);
        if (mode == QStringLiteral("codex-image")) {
            return Codex::runImageMode(argc, argv);
        }
        if (mode == QStringLiteral("watch")) {
            return runWatchMode(argc, argv);
        }
        if (mode == QStringLiteral("cmd")) {
            return runCmdMode(argc, argv);
        }
    }
    return runDaemonMode(argc, argv);
}
