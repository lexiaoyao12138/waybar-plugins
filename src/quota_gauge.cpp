#include "quota_gauge.h"
#include "ipc_common.h"
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QFile>
#include <QLocalSocket>
#include <QSaveFile>
#include <cmath>
#include <cstdio>

QString QuotaGauge::svg(double fiveHourRemaining, double weeklyRemaining, bool stale, const QString &glyph) {
    // Each semicircle has its own 0–100% scale. The right-hand end is fixed;
    // as remaining quota falls, both free ends retreat towards the right.
    QString svg = QStringLiteral("<svg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'><g fill='none' stroke-width='1.9' stroke-linecap='round'%1>")
        .arg(stale ? QStringLiteral(" opacity='0.45'") : QString());
    const auto arc = [](double percentage, bool upper, const QString &color, const QString &extra = QString()) {
        // Inset both ends by seven degrees to separate the windows, even at 100%.
        const double start = 7 * std::acos(-1.0) / 180.0;
        const double angle = (7 + 166 * qBound(0.0, percentage, 100.0) / 100.0) * std::acos(-1.0) / 180.0;
        const double sign = upper ? -1 : 1;
        const double sx = 12 + 10.1 * std::cos(start);
        const double sy = 12 + sign * 10.1 * std::sin(start);
        const double x = 12 + 10.1 * std::cos(angle);
        const double y = 12 + sign * 10.1 * std::sin(angle);
        return QStringLiteral("<path d='M %1 %2 A 10.1 10.1 0 0 %3 %4 %5' stroke='%6'%7/>")
            .arg(sx, 0, 'f', 4).arg(sy, 0, 'f', 4).arg(upper ? 0 : 1)
            .arg(x, 0, 'f', 4).arg(y, 0, 'f', 4).arg(color, extra);
    };
    for (bool upper : {true, false}) {
        const double remaining = upper ? fiveHourRemaining : weeklyRemaining;
        svg += arc(100, upper, QStringLiteral("#414651"), remaining < 0 ? QStringLiteral(" stroke-dasharray='0.5 3'") : QString());
        if (std::isfinite(remaining) && remaining > 0)
            svg += arc(remaining, upper, upper ? QStringLiteral("#a5b4df") : QStringLiteral("#8dbfb2"));
    }
    svg += QStringLiteral("<text x='12' y='12' text-anchor='middle' dominant-baseline='central' font-family='JetBrainsMono Nerd Font Propo' font-size='10.5' font-weight='normal' fill='#d8dce5' stroke='none'>%1</text>").arg(glyph.toHtmlEscaped());
    return svg + QStringLiteral("</g></svg>");
}

int QuotaGauge::runImageMode(int argc, char **argv, const QString &module, const QString &glyph, const QString &title) {
    QCoreApplication app(argc, argv);
    app.setApplicationName(QStringLiteral("omarchy-waybar"));
    QJsonObject quota;
    QLocalSocket socket;
    socket.connectToServer(Ipc::socketPath());
    if (socket.waitForConnected(300)) {
        socket.write(QJsonDocument(QJsonObject{{"op", "watch"}, {"module", module}}).toJson(QJsonDocument::Compact) + '\n');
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
    const QString svg = QuotaGauge::svg(quota.value("fiveHourRemaining").toDouble(-1),
                                        quota.value("weeklyRemaining").toDouble(-1),
                                        classes.contains(QStringLiteral("stale")), glyph);
    const QString directory = QStandardPaths::writableLocation(QStandardPaths::CacheLocation);
    if (!QDir().mkpath(directory)) return 1;
    const QString path = directory + '/' + module + QStringLiteral("-gauge.svg");
    QFile existing(path);
    const QByteArray bytes = svg.toUtf8();
    const bool unchanged = existing.open(QIODevice::ReadOnly) && existing.readAll() == bytes;
    existing.close();
    if (!unchanged) {
        QSaveFile image(path);
        if (!image.open(QIODevice::WriteOnly) || image.write(bytes) != bytes.size() || !image.commit()) return 1;
    }
    QString tooltip = title.toHtmlEscaped() + '\n';
    tooltip += quota.value("tooltip").toString(QStringLiteral("正在等待额度数据"));
    tooltip.replace('\n', QStringLiteral("&#10;"));
    const QByteArray output = (path + '\n' + tooltip + '\n').toUtf8();
    std::fwrite(output.constData(), 1, static_cast<size_t>(output.size()), stdout);
    return 0;
}
