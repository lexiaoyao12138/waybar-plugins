#include "quota_popup.h"
#include "antigravity_backend.h"
#include "codex_backend.h"
#include "shell_bridge.h"

#include <LayerShellQt/Window>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMargins>
#include <QRegion>

QuotaPopup::QuotaPopup(ShellBridge *bridge, CodexBackend *codex,
                       AntigravityBackend *antigravity, QObject *parent)
    : QObject(parent), m_bridge(bridge), m_codex(codex), m_antigravity(antigravity) {
    m_showTimer.setSingleShot(true);
    m_showTimer.setInterval(220);
    m_hideTimer.setSingleShot(true);
    m_hideTimer.setInterval(180);
    connect(&m_showTimer, &QTimer::timeout, this, [this] {
        if (m_window && m_barHovered && m_bridge->activePanel().isEmpty()) m_window->show();
    });
    connect(&m_hideTimer, &QTimer::timeout, this, &QuotaPopup::close);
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
        if (!visible) {
            m_popupHovered = false;
            m_showTimer.stop();
            m_hideTimer.stop();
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

void QuotaPopup::enter(const QString &module) {
    if (module != QStringLiteral("codex") && module != QStringLiteral("antigravity-gemini")
        && module != QStringLiteral("antigravity-claude")) return;
    if (!m_bridge->activePanel().isEmpty()) return;
    m_module = module;
    m_barHovered = true;
    m_hideTimer.stop();
    updateContent();
    if (m_window && !m_window->isVisible()) m_showTimer.start();
}

void QuotaPopup::leave(const QString &module) {
    // A late leave from the previous icon must not dismiss the next icon's popup.
    if (module != m_module) return;
    m_barHovered = false;
    m_showTimer.stop();
    scheduleHide();
}

void QuotaPopup::setHovered(bool hovered) {
    m_popupHovered = hovered;
    scheduleHide();
}

void QuotaPopup::scheduleHide() {
    if (m_barHovered || m_popupHovered) m_hideTimer.stop();
    else m_hideTimer.start();
}

void QuotaPopup::close() {
    m_showTimer.stop();
    m_hideTimer.stop();
    m_barHovered = false;
    m_popupHovered = false;
    if (m_window) m_window->hide();
}

void QuotaPopup::refresh() {
    if (m_module == QStringLiteral("codex")) m_codex->refresh();
    else if (m_module.startsWith(QStringLiteral("antigravity-"))) m_antigravity->refresh();
}

void QuotaPopup::updateContent() {
    const auto line = m_module == QStringLiteral("codex") ? m_codex->currentBarLine()
        : m_antigravity->currentBarLine(m_module.mid(12));
    m_details = QJsonDocument::fromJson(line).object().value(QStringLiteral("details"))
                    .toString(QStringLiteral("正在等待额度数据"));
    emit contentChanged();
}
