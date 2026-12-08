#pragma once

#include <QDate>
#include <QString>

struct ChineseCalendarDate {
    int year = 0;
    int month = 0;
    int day = 0;
    bool leapMonth = false;
    QString lunarLabel;
    QString solarTerm;
    QString fullLabel;
};

// Civil dates are interpreted using the Chinese calendar's UTC+08 rules,
// independently of the desktop's time zone. Call on the GUI thread.
ChineseCalendarDate chineseCalendarDate(const QDate &date);
