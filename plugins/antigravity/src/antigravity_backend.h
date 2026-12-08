#pragma once
#include "antigravity_quota.h"
#include <QDateTime>
#include <QPointer>
#include <QProcess>
#include <QTemporaryDir>
#include <QTimer>

class AntigravityBackend : public QObject {
    Q_OBJECT
public:
    explicit AntigravityBackend(QObject *parent = nullptr, const QString &executable = QString());
    ~AntigravityBackend() override;
    QByteArray currentBarLine(const QString &family) const { return m_lines.value(family); }
    void refresh();
signals:
    void barLineChanged(const QString &family, const QByteArray &line);
private:
    void publish();
    void readOutput();
    QString m_executable;
    QTemporaryDir m_directory;
    QPointer<QProcess> m_process;
    QTimer m_refreshTimer;
    QTimer m_timeout;
    QMap<QString, Antigravity::Quota> m_quotas = Antigravity::emptyQuotas();
    QMap<QString, QByteArray> m_lines;
    QByteArray m_buffer;
    QDateTime m_updated;
    QString m_error;
    QString m_processFailure;
};
