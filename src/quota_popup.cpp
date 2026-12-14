#include "quota_popup.h"
#include "antigravity_backend.h"
#include "codex_backend.h"
#include "shell_bridge.h"

#include <QJsonDocument>
#include <QJsonObject>
#include <QTimer>
#include <QDateTime>

QuotaPopup::QuotaPopup(ShellBridge *bridge, CodexBackend *codex,
                       AntigravityBackend *antigravity, QObject *parent)
    : QObject(parent), m_bridge(bridge), m_codex(codex), m_antigravity(antigravity) {
    m_countdownTimer.setInterval(1000);
    connect(&m_countdownTimer, &QTimer::timeout, this, [this] {
        m_now = QDateTime::currentSecsSinceEpoch();
        emit countdownChanged();
    });
    connect(m_bridge, &ShellBridge::activePanelChanged, this, &QuotaPopup::syncPanel);
    connect(m_codex, &CodexBackend::barLineChanged, this, [this] {
        if (m_opened && m_module == QStringLiteral("codex")) updateContent();
    });
    connect(m_antigravity, &AntigravityBackend::barLineChanged, this, [this](const QString &module) {
        if (m_opened && m_module == QStringLiteral("antigravity-") + module) updateContent();
    });
}

bool QuotaPopup::isQuotaPanel(const QString &module) {
    return module == QStringLiteral("codex") || module == QStringLiteral("antigravity-gemini")
        || module == QStringLiteral("antigravity-claude");
}

void QuotaPopup::syncPanel() {
    const QString module = m_bridge->activePanel();
    const bool opened = isQuotaPanel(module);
    if (opened) {
        m_module = module;
        updateContent();
        m_countdownTimer.start();
    } else {
        m_countdownTimer.stop();
    }
    if (m_opened != opened) {
        m_opened = opened;
        emit openedChanged();
    }
}

QString QuotaPopup::title() const {
    if (m_module == QStringLiteral("codex")) return QStringLiteral("OpenAI · Codex");
    if (m_module == QStringLiteral("antigravity-claude")) return QStringLiteral("Antigravity · Claude / GPT");
    return QStringLiteral("Antigravity · Gemini");
}

void QuotaPopup::toggle(const QString &module) {
    if (isQuotaPanel(module)) m_bridge->togglePanel(module);
}

void QuotaPopup::close() {
    if (m_opened) m_bridge->closePanel();
}

void QuotaPopup::refresh() {
    if (m_module == QStringLiteral("codex")) m_codex->refresh();
    else if (m_module.startsWith(QStringLiteral("antigravity-"))) m_antigravity->refresh();
}

void QuotaPopup::updateContent() {
    m_now = QDateTime::currentSecsSinceEpoch();
    const auto line = m_module == QStringLiteral("codex") ? m_codex->currentBarLine()
        : m_antigravity->currentBarLine(m_module.mid(12));
    const auto data = QJsonDocument::fromJson(line).object();
    m_windows = data.value(QStringLiteral("windows")).toArray();
    m_details = data.value(QStringLiteral("panelDetails"))
                    .toString(QStringLiteral("正在等待额度数据"));
    emit contentChanged();
    emit countdownChanged();
}

QString QuotaPopup::countdown(qint64 resetsAt, int minutes, qint64 now) {
    if (resetsAt <= 0) return minutes == 10080 ? QStringLiteral("--d --h") : QStringLiteral("--h --m");
    const qint64 unit = minutes == 10080 ? 3600 : 60;
    const qint64 remaining = qMax(qint64(0), resetsAt - now);
    const qint64 ticks = remaining / unit + (remaining % unit != 0);
    const qint64 base = minutes == 10080 ? 24 : 60;
    return (minutes == 10080 ? QStringLiteral("%1d %2h") : QStringLiteral("%1h %2m"))
        .arg(ticks / base, 2, 10, QLatin1Char('0'))
        .arg(ticks % base, 2, 10, QLatin1Char('0'));
}

QVariantList QuotaPopup::windows() const {
    QVariantList rows;
    const qint64 now = QDateTime::currentSecsSinceEpoch();
    for (const auto &value : m_windows) {
        auto row = value.toObject().toVariantMap();
        row.insert(QStringLiteral("countdown"), countdown(row.value("resetsAt").toLongLong(),
            row.value("minutes").toInt(), now));
        rows.append(row);
    }
    return rows;
}
