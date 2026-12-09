#pragma once

#include <QObject>
#include <QPointer>
#include <QQuickWindow>
#include <QJsonArray>
#include <QTimer>
#include <QVariantList>

class ShellBridge;
class CodexBackend;
class AntigravityBackend;

class QuotaPopup : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString title READ title NOTIFY contentChanged)
    Q_PROPERTY(QString details READ details NOTIFY contentChanged)
    Q_PROPERTY(QVariantList windows READ windows NOTIFY contentChanged)
public:
    QuotaPopup(ShellBridge *bridge, CodexBackend *codex, AntigravityBackend *antigravity,
               QObject *parent = nullptr);
    void setWindow(QQuickWindow *window);
    void toggle(const QString &module);
    QString title() const;
    QString details() const { return m_details; }
    QVariantList windows() const;
    static QString countdown(qint64 resetsAt, int minutes, qint64 now);
    Q_INVOKABLE void setHovered(bool hovered);
    Q_INVOKABLE void refresh();
    Q_INVOKABLE void close();
signals:
    void contentChanged();
private:
    void updateContent();
    void updateWindowGeometry();
    ShellBridge *m_bridge;
    CodexBackend *m_codex;
    AntigravityBackend *m_antigravity;
    QPointer<QQuickWindow> m_window;
    QString m_module;
    QString m_details;
    QJsonArray m_windows;
    QTimer m_hideTimer;
    QTimer m_countdownTimer;
    bool m_hovered = false;
};
