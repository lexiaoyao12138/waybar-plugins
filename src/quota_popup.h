#pragma once

#include <QObject>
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
    Q_PROPERTY(bool opened READ opened NOTIFY openedChanged)
    Q_PROPERTY(qint64 now READ now NOTIFY countdownChanged)
public:
    QuotaPopup(ShellBridge *bridge, CodexBackend *codex, AntigravityBackend *antigravity,
               QObject *parent = nullptr);
    void toggle(const QString &module);
    static bool isQuotaPanel(const QString &module);
    bool opened() const { return m_opened; }
    qint64 now() const { return m_now; }
    QString title() const;
    QString details() const { return m_details; }
    QVariantList windows() const;
    static QString countdown(qint64 resetsAt, int minutes, qint64 now);
    Q_INVOKABLE QString countdownText(qint64 resetsAt, int minutes, qint64 now) const {
        return countdown(resetsAt, minutes, now);
    }
    Q_INVOKABLE void refresh();
    Q_INVOKABLE void close();
signals:
    void contentChanged();
    void openedChanged();
    void countdownChanged();
private:
    void updateContent();
    void syncPanel();
    ShellBridge *m_bridge;
    CodexBackend *m_codex;
    AntigravityBackend *m_antigravity;
    QString m_module;
    QString m_details;
    QJsonArray m_windows;
    QTimer m_countdownTimer;
    bool m_opened = false;
    qint64 m_now = 0;
};
