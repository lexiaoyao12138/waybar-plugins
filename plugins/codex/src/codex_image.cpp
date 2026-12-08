#include "codex_image.h"
#include "codex_quota.h"
#include "ipc_common.h"

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QFile>
#include <QLocalSocket>
#include <QSaveFile>
#include <cstdio>

int Codex::runImageMode(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    app.setApplicationName(QStringLiteral("omarchy-waybar"));
    QJsonObject quota;
    QLocalSocket socket;
    socket.connectToServer(Ipc::socketPath());
    if (socket.waitForConnected(300)) {
        socket.write("{\"op\":\"watch\",\"module\":\"codex\"}\n");
        socket.flush();
        QByteArray response;
        QElapsedTimer deadline;
        deadline.start();
        while (!response.contains('\n') && response.size() < 1024 * 1024 && deadline.elapsed() < 1000) {
            if (socket.bytesAvailable() == 0 && !socket.waitForReadyRead(qMax(1, 1000 - int(deadline.elapsed())))) break;
            response += socket.readAll();
        }
        if (response.contains('\n')) quota = QJsonDocument::fromJson(response.left(response.indexOf('\n'))).object();
    }
    const QJsonArray classes = quota.value("class").toArray();
    const QString svg = Codex::gaugeSvg(quota.value("fiveHourRemaining").toDouble(-1),
                                        quota.value("weeklyRemaining").toDouble(-1),
                                        classes.contains(QStringLiteral("stale")));
    const QString directory = QStandardPaths::writableLocation(QStandardPaths::CacheLocation);
    if (!QDir().mkpath(directory)) return 1;
    const QString path = directory + QStringLiteral("/codex-gauge.svg");
    QFile existing(path);
    const QByteArray bytes = svg.toUtf8();
    const bool unchanged = existing.open(QIODevice::ReadOnly) && existing.readAll() == bytes;
    existing.close();
    if (!unchanged) {
        QSaveFile image(path);
        if (!image.open(QIODevice::WriteOnly) || image.write(bytes) != bytes.size() || !image.commit()) return 1;
    }
    QString tooltip = QStringLiteral("<span foreground='#a5b4df'>上半圈：5 小时</span> · <span foreground='#8dbfb2'>下半圈：7 天</span>\n");
    tooltip += quota.value("tooltip").toString(QStringLiteral("正在等待 Codex 额度数据"));
    tooltip.replace('\n', QStringLiteral("&#10;"));
    const QByteArray output = (path + '\n' + tooltip + '\n').toUtf8();
    std::fwrite(output.constData(), 1, static_cast<size_t>(output.size()), stdout);
    return 0;
}
