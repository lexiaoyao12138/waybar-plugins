#pragma once
#include <QString>

namespace QuotaGauge {
QString svg(double fiveHourRemaining, bool stale, const QString &glyph);
int runImageMode(int argc, char **argv, const QString &module, const QString &glyph, const QString &title);
}
