#pragma once

#include "codex_quota.h"
#include <QDateTime>
#include <QPointer>
#include <QProcess>
#include <QTimer>

class CodexBackend : public QObject {
    Q_OBJECT
public:
    explicit CodexBackend(QObject *parent = nullptr, const QString &executable = QString());
    ~CodexBackend() override;
    QByteArray currentBarLine() const { return m_barLine; }
    void refresh();

signals:
    void barLineChanged(const QByteArray &line);

private:
    void send(const QJsonObject &request);
    void readOutput();
    void finishRead(const QString &error = QString());
    void publish();

    QString m_executable;
    QPointer<QProcess> m_process;
    QTimer m_refreshTimer;
    QTimer m_timeout;
    QByteArray m_buffer;
    QByteArray m_barLine;
    Codex::Quota m_quota;
    QDateTime m_updated;
    QString m_error;
    bool m_finished = true;
    bool m_initialized = false;
};
