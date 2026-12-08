#include "chinese_calendar.h"
#include "third_party/sxtwl/sxtwl.h"

#include <array>
#include <memory>

ChineseCalendarDate chineseCalendarDate(const QDate &date) {
    // Restrict the UI to modern Gregorian dates; QDate supports a much wider
    // range than the astronomical library, including a different year zero.
    if (!date.isValid() || date.year() < 1900 || date.year() > 2100) return {};

    static const std::array<QString, 12> months = {
        QStringLiteral("正月"), QStringLiteral("二月"), QStringLiteral("三月"),
        QStringLiteral("四月"), QStringLiteral("五月"), QStringLiteral("六月"),
        QStringLiteral("七月"), QStringLiteral("八月"), QStringLiteral("九月"),
        QStringLiteral("十月"), QStringLiteral("冬月"), QStringLiteral("腊月")
    };
    static const std::array<QString, 30> days = {
        QStringLiteral("初一"), QStringLiteral("初二"), QStringLiteral("初三"),
        QStringLiteral("初四"), QStringLiteral("初五"), QStringLiteral("初六"),
        QStringLiteral("初七"), QStringLiteral("初八"), QStringLiteral("初九"),
        QStringLiteral("初十"), QStringLiteral("十一"), QStringLiteral("十二"),
        QStringLiteral("十三"), QStringLiteral("十四"), QStringLiteral("十五"),
        QStringLiteral("十六"), QStringLiteral("十七"), QStringLiteral("十八"),
        QStringLiteral("十九"), QStringLiteral("二十"), QStringLiteral("廿一"),
        QStringLiteral("廿二"), QStringLiteral("廿三"), QStringLiteral("廿四"),
        QStringLiteral("廿五"), QStringLiteral("廿六"), QStringLiteral("廿七"),
        QStringLiteral("廿八"), QStringLiteral("廿九"), QStringLiteral("三十")
    };
    // SXTWL indexes the terms from the winter solstice.
    static const std::array<QString, 24> terms = {
        QStringLiteral("冬至"), QStringLiteral("小寒"), QStringLiteral("大寒"),
        QStringLiteral("立春"), QStringLiteral("雨水"), QStringLiteral("惊蛰"),
        QStringLiteral("春分"), QStringLiteral("清明"), QStringLiteral("谷雨"),
        QStringLiteral("立夏"), QStringLiteral("小满"), QStringLiteral("芒种"),
        QStringLiteral("夏至"), QStringLiteral("小暑"), QStringLiteral("大暑"),
        QStringLiteral("立秋"), QStringLiteral("处暑"), QStringLiteral("白露"),
        QStringLiteral("秋分"), QStringLiteral("寒露"), QStringLiteral("霜降"),
        QStringLiteral("立冬"), QStringLiteral("小雪"), QStringLiteral("大雪")
    };

    std::unique_ptr<Day> lunar(sxtwl::fromSolar(date.year(), date.month(), date.day()));
    ChineseCalendarDate result;
    result.year = lunar->getLunarYear(true);
    result.month = lunar->getLunarMonth();
    result.day = lunar->getLunarDay();
    result.leapMonth = lunar->isLunarLeap();
    if (result.month < 1 || result.month > 12 || result.day < 1 || result.day > 30) return {};
    const QString month = (result.leapMonth ? QStringLiteral("闰") : QString()) + months[result.month - 1];
    result.lunarLabel = result.day == 1 ? month : days[result.day - 1];
    if (lunar->hasJieQi()) {
        const auto term = lunar->getJieQi();
        if (term < terms.size()) result.solarTerm = terms[term];
    }
    result.fullLabel = QStringLiteral("农历%1年%2%3").arg(result.year).arg(month, days[result.day - 1]);
    if (!result.solarTerm.isEmpty()) result.fullLabel += QStringLiteral(" · ") + result.solarTerm;
    return result;
}
