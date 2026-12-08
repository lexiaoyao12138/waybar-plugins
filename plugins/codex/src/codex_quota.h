#pragma once

#include <QJsonObject>
#include <QStringList>

namespace Codex {
struct Quota {
    QString text;
    QString tooltip;
    QStringList classes;
    bool available = false;
    double fiveHourRemaining = -1;
    double weeklyRemaining = -1;
};

Quota parseQuota(const QJsonObject &result);
QString gaugeSvg(double fiveHourRemaining, double weeklyRemaining, bool stale = false);
}
