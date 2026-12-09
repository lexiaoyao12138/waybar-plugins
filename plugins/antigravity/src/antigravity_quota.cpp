#include "antigravity_quota.h"
#include <QDateTime>
#include <QJsonArray>
#include <cmath>

QMap<QString, Antigravity::Quota> Antigravity::emptyQuotas() {
    return {{QStringLiteral("gemini"), {QStringLiteral("Antigravity · Gemini"), QString(), -1, -1, {}}},
            {QStringLiteral("claude"), {QStringLiteral("Antigravity · Claude / GPT"), QString(), -1, -1, {}}}};
}

std::optional<QMap<QString, Antigravity::Quota>> Antigravity::parseReport(const QJsonObject &report) {
    const QJsonObject command = report.value("command").toObject();
    const auto groups = command.value("data").toObject().value("groups");
    if (report.value("status").toString() != QStringLiteral("SUCCESS") ||
        command.value("name").toString() != QStringLiteral("usage") || !groups.isArray()) return std::nullopt;
    auto quotas = emptyQuotas();
    QMap<QString, QMap<bool, QString>> details;
    QMap<QString, QMap<bool, QJsonObject>> windows;
    for (const auto &groupValue : groups.toArray()) {
        for (const auto &bucketValue : groupValue.toObject().value("buckets").toArray()) {
            const QJsonObject bucket = bucketValue.toObject();
            const QString id = bucket.value("id").toString();
            // Match stable IDs, not localized labels or ordering.
            QString family;
            bool weekly;
            if (id == "gemini-weekly" || id == "gemini-5h") family = QStringLiteral("gemini");
            else if (id == "3p-weekly" || id == "3p-5h") family = QStringLiteral("claude");
            else continue;
            weekly = id.endsWith(QStringLiteral("-weekly"));
            const auto fraction = bucket.value("remaining_fraction");
            if (bucket.value("disabled").toBool() || bucket.value("isDisabled").toBool() ||
                (bucket.contains("enabled") && !bucket.value("enabled").toBool()) ||
                !fraction.isDouble() || !std::isfinite(fraction.toDouble()) ||
                fraction.toDouble() < 0 || fraction.toDouble() > 1) continue;
            auto &quota = quotas[family];
            double &remaining = weekly ? quota.weeklyRemaining : quota.fiveHourRemaining;
            const double percent = fraction.toDouble() * 100;
            if (remaining >= 0 && percent >= remaining) continue;
            remaining = percent;
            QString line = QStringLiteral("%1：剩余 %2%")
                .arg(weekly ? QStringLiteral("7 天") : QStringLiteral("5 小时"))
                .arg(percent, 0, 'f', 2);
            const QDateTime reset = QDateTime::fromString(bucket.value("reset_time").toString(), Qt::ISODate);
            windows[family][weekly] = QJsonObject{{"group", QString()},
                {"label", weekly ? QStringLiteral("周额度") : QStringLiteral("5 小时")},
                {"minutes", weekly ? 10080 : 300}, {"remaining", percent},
                {"resetsAt", reset.isValid() && reset.toSecsSinceEpoch() > 0 ? reset.toSecsSinceEpoch() : 0}};
            // The CLI uses epoch zero for windows which have not started yet.
            if (reset.isValid() && reset.toSecsSinceEpoch() > 0)
                line += QStringLiteral("，重置 %1").arg(reset.toLocalTime().toString("MM-dd HH:mm"));
            details[family][weekly] = line;
        }
    }
    for (auto it = quotas.begin(); it != quotas.end(); ++it) {
        it->tooltip = details.value(it.key()).values().join('\n');
        for (const auto &window : windows.value(it.key())) it->windows.append(window);
    }
    return quotas;
}
