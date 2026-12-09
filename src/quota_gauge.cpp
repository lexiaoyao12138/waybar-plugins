#include "quota_gauge.h"
#include "ipc_common.h"
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QFile>
#include <QLocalSocket>
#include <QSaveFile>
#include <cmath>
#include <cstdio>

QString QuotaGauge::svg(double fiveHourRemaining, bool stale, const QString &glyph) {
    // The entire ring represents the five-hour window, clockwise from the top.
    QString svg = QStringLiteral("<svg xmlns='http://www.w3.org/2000/svg' width='24' height='24' viewBox='0 0 24 24'><g fill='none' stroke-width='1.9' stroke-linecap='round'%1>")
        .arg(stale ? QStringLiteral(" opacity='0.45'") : QString());
    const bool available = std::isfinite(fiveHourRemaining) && fiveHourRemaining >= 0;
    svg += QStringLiteral("<circle cx='12' cy='12' r='10.1' stroke='#414651'%1/>")
        .arg(available ? QString() : QStringLiteral(" stroke-dasharray='0.5 3'"));
    if (available && fiveHourRemaining > 0) {
        const double circumference = 2 * std::acos(-1.0) * 10.1;
        const double fraction = qBound(0.0, fiveHourRemaining, 100.0) / 100.0;
        const QString dash = fraction < 1
            ? QStringLiteral(" stroke-dasharray='%1 %2'")
                .arg(circumference * fraction, 0, 'f', 4).arg(circumference, 0, 'f', 4)
            : QString();
        svg += QStringLiteral("<circle cx='12' cy='12' r='10.1' stroke='#a5b4df' transform='rotate(-90 12 12)'%1/>").arg(dash);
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
