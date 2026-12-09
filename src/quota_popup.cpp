#include "quota_popup.h"
#include "antigravity_backend.h"
#include "codex_backend.h"
#include "shell_bridge.h"

#include <LayerShellQt/Window>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMargins>
#include <QRegion>
#include <QTimer>
#include <QDateTime>

QuotaPopup::QuotaPopup(ShellBridge *bridge, CodexBackend *codex,
                       AntigravityBackend *antigravity, QObject *parent)
    : QObject(parent), m_bridge(bridge), m_codex(codex), m_antigravity(antigravity) {
    m_hideTimer.setSingleShot(true);
    connect(&m_hideTimer, &QTimer::timeout, this, &QuotaPopup::close);
    m_countdownTimer.setInterval(1000);
    connect(&m_countdownTimer, &QTimer::timeout, this, &QuotaPopup::contentChanged);
    connect(m_bridge, &ShellBridge::activePanelChanged, this, [this] {
        if (!m_bridge->activePanel().isEmpty()) close();
    });
    connect(m_bridge, &ShellBridge::barHeightChanged, this, &QuotaPopup::updateWindowGeometry);
    connect(m_codex, &CodexBackend::barLineChanged, this, [this] { updateContent(); });
    connect(m_antigravity, &AntigravityBackend::barLineChanged, this, [this] { updateContent(); });
}

void QuotaPopup::setWindow(QQuickWindow *window) {
    m_window = window;
    if (!window) return;
    if (auto *layer = LayerShellQt::Window::get(window)) {
        layer->setScope(QStringLiteral("omarchy-waybar-quota"));
        layer->setLayer(LayerShellQt::Window::LayerOverlay);
        layer->setAnchors(LayerShellQt::Window::AnchorTop);
        layer->setExclusiveZone(-1);
        layer->setWantsToBeOnActiveScreen(true);
        layer->setActivateOnShow(false);
        layer->setKeyboardInteractivity(LayerShellQt::Window::KeyboardInteractivityNone);
    }
    connect(window, &QWindow::widthChanged, this, [this] {
        QTimer::singleShot(0, this, &QuotaPopup::updateWindowGeometry);
    });
    connect(window, &QWindow::heightChanged, this, [this] {
        QTimer::singleShot(0, this, &QuotaPopup::updateWindowGeometry);
    });
    updateWindowGeometry();
    connect(window, &QWindow::visibleChanged, this, [this](bool visible) {
        if (visible) m_countdownTimer.start();
        else {
            m_countdownTimer.stop();
            m_hideTimer.stop();
            m_hovered = false;
        }
    });
}

void QuotaPopup::updateWindowGeometry() {
    if (!m_window) return;
    const int top = m_window->property("shadowTopPadding").toInt();
    if (auto *layer = LayerShellQt::Window::get(m_window))
        layer->setMargins(QMargins(0, qMax(0, m_bridge->barHeight() + 8 - top), 0, 0));
    const QVariant rect = m_window->property("inputRect");
    if (rect.isValid()) m_window->setMask(QRegion(rect.toRect()));
}

QString QuotaPopup::title() const {
    if (m_module == QStringLiteral("codex")) return QStringLiteral("OpenAI · Codex");
    if (m_module == QStringLiteral("antigravity-claude")) return QStringLiteral("Antigravity · Claude / GPT");
    return QStringLiteral("Antigravity · Gemini");
}

void QuotaPopup::toggle(const QString &module) {
    if (module != QStringLiteral("codex") && module != QStringLiteral("antigravity-gemini")
        && module != QStringLiteral("antigravity-claude")) return;
    if (!m_window) return;
    if (module == m_module && m_window->isVisible()) {
        close();
        return;
    }
    m_bridge->closePanel();
    m_module = module;
    updateContent();
    m_window->show();
    // Allow time to move from the clicked bar icon into the popup.
    if (!m_hovered) m_hideTimer.start(1200);
}

void QuotaPopup::setHovered(bool hovered) {
    if (!m_window || !m_window->isVisible()) return;
    m_hovered = hovered;
    if (hovered) m_hideTimer.stop();
    else if (m_window && m_window->isVisible()) m_hideTimer.start(250);
}

void QuotaPopup::close() {
    m_hideTimer.stop();
    if (m_window) m_window->hide();
}

void QuotaPopup::refresh() {
    if (m_module == QStringLiteral("codex")) m_codex->refresh();
    else if (m_module.startsWith(QStringLiteral("antigravity-"))) m_antigravity->refresh();
}

void QuotaPopup::updateContent() {
    const auto line = m_module == QStringLiteral("codex") ? m_codex->currentBarLine()
        : m_antigravity->currentBarLine(m_module.mid(12));
    const auto data = QJsonDocument::fromJson(line).object();
    m_windows = data.value(QStringLiteral("windows")).toArray();
    m_details = data.value(QStringLiteral("panelDetails"))
                    .toString(QStringLiteral("正在等待额度数据"));
    emit contentChanged();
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
