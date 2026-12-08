#include "weather_model.h"

#include <QDateTime>
#include <QJsonArray>
#include <QLocale>
#include <cmath>

namespace {
double number(const QJsonValue &value) {
    if (value.isDouble()) return value.toDouble();
    if (!value.isString()) return Weather::missing;
    bool ok = false;
    const double result = value.toString().toDouble(&ok);
    return ok && std::isfinite(result) ? result : Weather::missing;
}
QString firstValue(const QJsonValue &value) {
    return value.toArray().first().toObject().value(QStringLiteral("value")).toString();
}
int wttrCode(int code) {
    switch (code) {
    case 113: return 0;
    case 116: return 2;
    case 119: case 122: return 3;
    case 143: case 248: case 260: return 45;
    case 200: case 386: case 389: case 392: case 395: return 95;
    case 179: case 227: case 230: case 323: case 326: case 329: case 332:
    case 335: case 338: case 368: case 371: return 73;
    case 182: case 185: case 281: case 284: case 311: case 314:
    case 317: case 320: case 350: case 362: case 365: case 374: case 377: return 66;
    case 176: case 263: case 266: case 293: case 296: case 353: return 61;
    default: return 63;
    }
}
}

namespace Weather {
QString iconForCode(int code, bool night) {
    if (code == 0) return night ? QStringLiteral("") : QStringLiteral("");
    if (code == 1 || code == 2) return night ? QStringLiteral("") : QStringLiteral("");
    if (code == 45 || code == 48) return night ? QStringLiteral("\ue346") : QStringLiteral("\ue313");
    if (code >= 95 && code <= 99) return QStringLiteral("");
    if ((code >= 71 && code <= 77) || code == 85 || code == 86) return QStringLiteral("");
    if (code == 56 || code == 57 || code == 66 || code == 67) return QStringLiteral("");
    if ((code >= 51 && code <= 65) || (code >= 80 && code <= 82)) return QStringLiteral("");
    return QStringLiteral("");
}

QString descriptionForCode(int code) {
    if (code == 0) return QStringLiteral("晴");
    if (code == 1 || code == 2) return QStringLiteral("多云");
    if (code == 45 || code == 48) return QStringLiteral("雾");
    if (code >= 95 && code <= 99) return QStringLiteral("雷雨");
    if ((code >= 71 && code <= 77) || code == 85 || code == 86) return QStringLiteral("雪");
    if (code == 56 || code == 57 || code == 66 || code == 67) return QStringLiteral("冻雨");
    if ((code >= 51 && code <= 65) || (code >= 80 && code <= 82)) return QStringLiteral("雨");
    return QStringLiteral("阴");
}

QString temperature(double celsius, bool imperial, bool unit) {
    if (!std::isfinite(celsius)) return QStringLiteral("—");
    const double value = imperial ? celsius * 9.0 / 5.0 + 32 : celsius;
    return QString::number(std::lround(value)) + (unit ? (imperial ? QStringLiteral("°F") : QStringLiteral("°C")) : QStringLiteral("°"));
}

std::optional<Report> parseOpenMeteo(const QJsonObject &json) {
    const auto current = json.value(QStringLiteral("current")).toObject();
    Report report;
    report.temperature = number(current.value(QStringLiteral("temperature_2m")));
    if (!std::isfinite(report.temperature) || !current.value(QStringLiteral("weather_code")).isDouble()) return std::nullopt;
    report.feelsLike = number(current.value(QStringLiteral("apparent_temperature")));
    report.windKmph = number(current.value(QStringLiteral("wind_speed_10m")));
    report.humidity = number(current.value(QStringLiteral("relative_humidity_2m")));
    const int code = current.value(QStringLiteral("weather_code")).toInt();
    report.icon = iconForCode(code, current.value(QStringLiteral("is_day")).toInt(1) == 0);
    report.description = descriptionForCode(code);
    report.source = QStringLiteral("Open-Meteo");
    const auto daily = json.value(QStringLiteral("daily")).toObject();
    const auto dates = daily.value(QStringLiteral("time")).toArray();
    const auto minima = daily.value(QStringLiteral("temperature_2m_min")).toArray();
    const auto maxima = daily.value(QStringLiteral("temperature_2m_max")).toArray();
    const auto codes = daily.value(QStringLiteral("weather_code")).toArray();
    // Compare dates in the forecast location's time zone, not the desktop's.
    QDate today = QDate::fromString(current.value(QStringLiteral("time")).toString().left(10), Qt::ISODate);
    if (!today.isValid()) today = QDate::currentDate();
    for (qsizetype i = 0; i < dates.size() && report.days.size() < 3; ++i) {
        const QDate date = QDate::fromString(dates[i].toString(), Qt::ISODate);
        if (!date.isValid() || date <= today) continue;
        report.days.append({date, number(minima.at(i)), number(maxima.at(i)), iconForCode(codes.at(i).toInt(3))});
    }
    return report;
}

std::optional<Report> parseWttr(const QJsonObject &json) {
    const auto current = json.value(QStringLiteral("current_condition")).toArray().first().toObject();
    Report report;
    report.temperature = number(current.value(QStringLiteral("temp_C")));
    if (!std::isfinite(report.temperature) || current.value(QStringLiteral("weatherCode")).isUndefined()) return std::nullopt;
    report.feelsLike = number(current.value(QStringLiteral("FeelsLikeC")));
    report.windKmph = number(current.value(QStringLiteral("windspeedKmph")));
    report.humidity = number(current.value(QStringLiteral("humidity")));
    const int code = wttrCode(current.value(QStringLiteral("weatherCode")).toVariant().toInt());
    const auto days = json.value(QStringLiteral("weather")).toArray();
    const QLocale english(QLocale::English, QLocale::UnitedStates);
    const QDateTime local = english.toDateTime(current.value(QStringLiteral("localObsDateTime")).toString(), QStringLiteral("yyyy-MM-dd hh:mm AP"));
    const auto astronomy = days.first().toObject().value(QStringLiteral("astronomy")).toArray().first().toObject();
    const QTime sunrise = english.toTime(astronomy.value(QStringLiteral("sunrise")).toString(), QStringLiteral("hh:mm AP"));
    const QTime sunset = english.toTime(astronomy.value(QStringLiteral("sunset")).toString(), QStringLiteral("hh:mm AP"));
    const bool night = local.isValid() && sunrise.isValid() && sunset.isValid()
        && (local.time() < sunrise || local.time() >= sunset);
    report.icon = iconForCode(code, night);
    report.description = descriptionForCode(code);
    report.place = firstValue(json.value(QStringLiteral("nearest_area")).toArray().first().toObject().value(QStringLiteral("areaName")));
    report.source = QStringLiteral("wttr.in");
    const QDate today = local.isValid() ? local.date() : QDate::currentDate();
    for (const auto &entry : days) {
        const auto day = entry.toObject();
        const QDate date = QDate::fromString(day.value(QStringLiteral("date")).toString(), Qt::ISODate);
        if (!date.isValid() || date <= today || report.days.size() >= 3) continue;
        int distance = 9999;
        int dayCode = 119;
        for (const auto &hour : day.value(QStringLiteral("hourly")).toArray()) {
            const auto h = hour.toObject();
            const int delta = std::abs(h.value(QStringLiteral("time")).toVariant().toInt() - 1200);
            if (delta < distance) { distance = delta; dayCode = h.value(QStringLiteral("weatherCode")).toVariant().toInt(); }
        }
        report.days.append({date, number(day.value(QStringLiteral("mintempC"))), number(day.value(QStringLiteral("maxtempC"))), iconForCode(wttrCode(dayCode))});
    }
    return report;
}
}
