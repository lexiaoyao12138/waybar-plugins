#pragma once

#include <QObject>
#include <QPointer>
#include <QQuickWindow>
#include <QTimer>

class ShellBridge;
class CodexBackend;
class AntigravityBackend;

class QuotaPopup : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString title READ title NOTIFY contentChanged)
    Q_PROPERTY(QString details READ details NOTIFY contentChanged)
public:
    QuotaPopup(ShellBridge *bridge, CodexBackend *codex, AntigravityBackend *antigravity,
               QObject *parent = nullptr);
    void setWindow(QQuickWindow *window);
    void enter(const QString &module);
    void leave(const QString &module);
    QString title() const;
    QString details() const { return m_details; }
    Q_INVOKABLE void setHovered(bool hovered);
    Q_INVOKABLE void refresh();
    Q_INVOKABLE void close();
signals:
    void contentChanged();
private:
    void updateContent();
    void scheduleHide();
    void updateWindowGeometry();
    ShellBridge *m_bridge;
    CodexBackend *m_codex;
    AntigravityBackend *m_antigravity;
    QPointer<QQuickWindow> m_window;
    QTimer m_showTimer;
    QTimer m_hideTimer;
    QString m_module;
    QString m_details;
    bool m_barHovered = false;
    bool m_popupHovered = false;
};
