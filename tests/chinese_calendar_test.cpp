#include "chinese_calendar.h"

#include <QCoreApplication>
#include <QDebug>
#include <QSet>
#include <cstdlib>

void require(bool condition, const char *message) {
    if (!condition) {
        qCritical() << message;
        std::exit(1);
    }
}

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    auto lunar = chineseCalendarDate(QDate(2026, 2, 17));
    require(lunar.year == 2026 && lunar.month == 1 && lunar.day == 1, "2026 Chinese New Year");
    require(lunar.lunarLabel == QStringLiteral("正月"), "First day shows lunar month");
    lunar = chineseCalendarDate(QDate(2025, 7, 25));
    require(lunar.month == 6 && lunar.day == 1 && lunar.leapMonth, "2025 leap sixth month");
    require(lunar.lunarLabel == QStringLiteral("闰六月"), "Leap month label");
    lunar = chineseCalendarDate(QDate(2026, 12, 8));
    require(lunar.month == 10 && lunar.day == 30 && lunar.lunarLabel == QStringLiteral("三十"), "30th lunar day");
    lunar = chineseCalendarDate(QDate(2026, 12, 9));
    require(lunar.month == 11 && lunar.day == 1 && lunar.lunarLabel == QStringLiteral("冬月"), "Lunar month rollover");

    const int termDays[12][2] = {
        {5, 20}, {4, 18}, {5, 20}, {5, 20}, {5, 21}, {5, 21},
        {7, 23}, {7, 23}, {7, 23}, {8, 23}, {7, 22}, {7, 22}
    };
    QSet<QString> terms;
    for (QDate date(2026, 1, 1); date.year() == 2026; date = date.addDays(1)) {
        const auto info = chineseCalendarDate(date);
        require(!info.lunarLabel.isEmpty(), "All dates have lunar labels");
        const bool expected = date.day() == termDays[date.month() - 1][0]
                           || date.day() == termDays[date.month() - 1][1];
        require((!info.solarTerm.isEmpty()) == expected, "2026 HKO solar term dates");
        if (expected) terms.insert(info.solarTerm);
    }
    require(terms.size() == 24, "24 distinct solar terms");
    require(chineseCalendarDate(QDate(2026, 2, 4)).solarTerm == QStringLiteral("立春"), "Start of spring");
    require(chineseCalendarDate(QDate(2026, 12, 22)).solarTerm == QStringLiteral("冬至"), "Winter solstice");
    require(chineseCalendarDate(QDate()).lunarLabel.isEmpty(), "Invalid date");
    require(chineseCalendarDate(QDate(1899, 12, 31)).lunarLabel.isEmpty(), "Lower range guard");
    require(chineseCalendarDate(QDate(2101, 1, 1)).lunarLabel.isEmpty(), "Upper range guard");
    require(!chineseCalendarDate(QDate(1900, 1, 1)).lunarLabel.isEmpty(), "First supported date");
    require(!chineseCalendarDate(QDate(2100, 12, 31)).lunarLabel.isEmpty(), "Last supported date");
    qInfo() << "Chinese calendar tests passed";
}
