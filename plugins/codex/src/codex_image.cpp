#include "codex_image.h"
#include "quota_gauge.h"

int Codex::runImageMode(int argc, char **argv) {
    return QuotaGauge::runImageMode(argc, argv, QStringLiteral("codex"), QString(QChar(0xec81)), QStringLiteral("Codex"));
}
