#pragma once
#include <QString>

namespace QuotaGauge {
QString svg(double fiveHourRemaining, double weeklyRemaining, bool stale, const QString &glyph);
int runImageMode(int argc, char **argv, const QString &module, const QString &glyph, const QString &title);
}
