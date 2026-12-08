#include "codex_quota.h"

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
            if (credits.value("unlimited").toBool()) details << QStringLiteral("积分：不限量");
            else {
                const auto balance = credits.value("balance");
                const QString value = balance.isString() ? balance.toString() : balance.isDouble() ? QString::number(balance.toDouble()) : QStringLiteral("未知");
                details << QStringLiteral("积分余额：%1").arg(value);
            }
        }
        if (!bucket.value("rateLimitReachedType").isNull() && !bucket.value("rateLimitReachedType").isUndefined())
            details << QStringLiteral("已达到服务端用量限制");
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
    return quota;
}

QString Codex::gaugeSvg(double fiveHourRemaining, double weeklyRemaining, bool stale) {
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
    svg += QStringLiteral("<text x='12' y='12' text-anchor='middle' dominant-baseline='central' font-family='JetBrainsMono Nerd Font Propo' font-size='10.5' font-weight='normal' fill='#d8dce5' stroke='none'>&#xec81;</text>");
    return svg + QStringLiteral("</g></svg>");
}
