#pragma once

#include <QDate>
#include <QJsonObject>
#include <QList>
#include <QString>
#include <limits>
#include <optional>

namespace Weather {
inline constexpr double missing = std::numeric_limits<double>::quiet_NaN();
struct ForecastDay {
    QDate date;
    double minimum = missing;
    double maximum = missing;
    QString icon;
};
struct Report {
    double temperature = missing;
    double feelsLike = missing;
    double windKmph = missing;
    double humidity = missing;
    QString icon;
    QString description;
    QString place;
    QString source;
    QList<ForecastDay> days;
};
QString iconForCode(int code, bool night = false);
QString descriptionForCode(int code);
std::optional<Report> parseOpenMeteo(const QJsonObject &json);
std::optional<Report> parseWttr(const QJsonObject &json);
QString temperature(double celsius, bool imperial, bool unit = true);
}
