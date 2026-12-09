#pragma once

#include <QJsonObject>
#include <QJsonArray>
#include <QStringList>

namespace Codex {
struct Quota {
    QString text;
    QString tooltip;
    QString notes;
    QJsonArray windows;
    QStringList classes;
    bool available = false;
    double fiveHourRemaining = -1;
    double weeklyRemaining = -1;
};

Quota parseQuota(const QJsonObject &result);
QString gaugeSvg(double fiveHourRemaining, bool stale = false);
}
