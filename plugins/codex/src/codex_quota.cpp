#include "codex_quota.h"
#include "quota_gauge.h"

#include <QDateTime>
#include <cmath>

namespace {
QString windowName(int minutes) {
    if (minutes <= 0) return QStringLiteral("额度窗口");
    if (minutes % 1440 == 0) return QStringLiteral("%1 天").arg(minutes / 1440);
    if (minutes % 60 == 0) return QStringLiteral("%1 小时").arg(minutes / 60);
    return QStringLiteral("%1 分钟").arg(minutes);
}
}

Codex::Quota Codex::parseQuota(const QJsonObject &result) {
    Quota quota;
    QJsonObject buckets = result.value("rateLimitsByLimitId").toObject();
    const QJsonObject legacy = result.value("rateLimits").toObject();
    if (buckets.isEmpty() && !legacy.isEmpty()) {
        const QString id = legacy.value("limitId").toString(QStringLiteral("codex"));
        buckets.insert(id, legacy);
    }
    QString selected = buckets.contains("codex") ? QStringLiteral("codex") : buckets.keys().value(0);
    if (!buckets.contains("codex") && !legacy.isEmpty()) {
        selected = legacy.value("limitId").toString(QStringLiteral("codex"));
        buckets.insert(selected, legacy);
    }

    QStringList details;
    QStringList notes;
    QStringList percentages;
    bool selectedCredits = false;
    double minimum = 100;
    for (auto it = buckets.constBegin(); it != buckets.constEnd(); ++it) {
        const QJsonObject bucket = it.value().toObject();
        QString heading = bucket.value("limitName").toString();
        if (heading.isEmpty()) heading = it.key();
        const QString plan = bucket.value("planType").toString();
        if (!plan.isEmpty()) heading += QStringLiteral(" · %1").arg(plan);
        details << heading;
        for (const QString &key : {QStringLiteral("primary"), QStringLiteral("secondary")}) {
            const QJsonObject window = bucket.value(key).toObject();
            const auto used = window.value("usedPercent");
            // Missing/null usage means unknown, never 100% remaining.
            if (!used.isDouble() || !std::isfinite(used.toDouble())) continue;
            const double remaining = qBound(0.0, 100.0 - used.toDouble(), 100.0);
            const QString percent = QString::number(remaining, 'f', remaining == std::floor(remaining) ? 0 : 1) + '%';
            QString line = QStringLiteral("%1：剩余 %2").arg(windowName(window.value("windowDurationMins").toInt()), percent);
            const auto reset = window.value("resetsAt");
            quota.windows.append(QJsonObject{{"group", heading},
                {"label", windowName(window.value("windowDurationMins").toInt())},
                {"minutes", window.value("windowDurationMins").toInt()},
                {"remaining", remaining}, {"resetsAt", reset.toInteger() > 0 ? reset.toInteger() : 0}});
            if (reset.isDouble() && reset.toDouble() > 0) {
                line += QStringLiteral("，重置 %1").arg(QDateTime::fromSecsSinceEpoch(reset.toInteger()).toLocalTime().toString("MM-dd HH:mm"));
            }
            details << line;
            quota.available = true;
            if (it.key() == selected) {
                const int minutes = window.value("windowDurationMins").toInt();
                if (minutes == 300) quota.fiveHourRemaining = remaining;
                if (minutes == 10080) quota.weeklyRemaining = remaining;
                percentages << percent;
                minimum = qMin(minimum, remaining);
            }
        }
        const QJsonObject credits = bucket.value("credits").toObject();
        if (credits.value("hasCredits").toBool() || credits.value("unlimited").toBool()) {
            quota.available = true;
            if (it.key() == selected) selectedCredits = true;
            if (credits.value("unlimited").toBool()) {
                details << QStringLiteral("积分：不限量");
                notes << heading + QStringLiteral(" · 积分：不限量");
            }
            else {
                const auto balance = credits.value("balance");
                const QString value = balance.isString() ? balance.toString() : balance.isDouble() ? QString::number(balance.toDouble()) : QStringLiteral("未知");
                details << QStringLiteral("积分余额：%1").arg(value);
                notes << QStringLiteral("%1 · 积分余额：%2").arg(heading, value);
            }
        }
        if (!bucket.value("rateLimitReachedType").isNull() && !bucket.value("rateLimitReachedType").isUndefined()) {
            details << QStringLiteral("已达到服务端用量限制");
            notes << heading + QStringLiteral(" · 已达到服务端用量限制");
        }
        details << QString();
    }
    quota.text = percentages.isEmpty() ? QStringLiteral("Codex --") : QStringLiteral("Codex %1").arg(percentages.join(QStringLiteral(" · ")));
    if (selectedCredits && percentages.isEmpty()) quota.text = QStringLiteral("Codex 积分");
    quota.tooltip = details.join('\n').trimmed();
    if (!percentages.isEmpty()) {
        if (minimum <= 10) quota.classes << QStringLiteral("critical");
        else if (minimum <= 25) quota.classes << QStringLiteral("warning");
    }
    if (!quota.available) quota.tooltip = QStringLiteral("账户未返回可用的套餐额度窗口。请确认 Codex 已使用 ChatGPT 账户登录。\nAPI Key 用量不能作为套餐剩余额度。" );
    quota.notes = quota.available ? notes.join('\n') : quota.tooltip;
    return quota;
}

QString Codex::gaugeSvg(double fiveHourRemaining, bool stale) {
    return QuotaGauge::svg(fiveHourRemaining, stale, QString(QChar(0xec81)));
}
