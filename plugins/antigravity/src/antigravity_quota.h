#pragma once
#include <QJsonObject>
#include <QJsonArray>
#include <QMap>
#include <QString>
#include <optional>

namespace Antigravity {
struct Quota {
    QString title;
    QString tooltip;
    double fiveHourRemaining = -1;
    double weeklyRemaining = -1;
    QJsonArray windows;
    bool available() const { return fiveHourRemaining >= 0 || weeklyRemaining >= 0; }
};
QMap<QString, Quota> emptyQuotas();
std::optional<QMap<QString, Quota>> parseReport(const QJsonObject &report);
}
