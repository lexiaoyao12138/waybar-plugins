#include "antigravity_backend.h"
#include "ipc_common.h"
#include <QFile>
#include <QFileInfo>
#include <QProcessEnvironment>

AntigravityBackend::AntigravityBackend(QObject *parent, const QString &executable)
    : QObject(parent), m_executable(executable), m_directory(QDir::tempPath() + QStringLiteral("/omarchy-agy-XXXXXX")) {
    if (m_executable.isEmpty()) m_executable = qEnvironmentVariable("OMARCHY_AGY_BIN");
    if (m_executable.isEmpty()) m_executable = QStandardPaths::findExecutable(QStringLiteral("agy"));
    if (m_executable.isEmpty()) {
        const QString local = QDir::homePath() + QStringLiteral("/.local/bin/agy");
        if (QFileInfo(local).isExecutable()) m_executable = local;
    }
    // A passive quota refresh must not open an OAuth browser if sign-in expires.
    if (m_directory.isValid()) {
        for (const QString &name : {QStringLiteral("xdg-open"), QStringLiteral("open")}) {
            QFile launcher(m_directory.filePath(name));
            if (!launcher.open(QIODevice::WriteOnly) || launcher.write("#!/bin/sh\nexit 1\n") < 0 ||
                !launcher.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner)) {
                m_error = QStringLiteral("无法准备独立的额度查询目录。");
                break;
            }
        }
    } else m_error = QStringLiteral("无法创建独立的额度查询目录。");
    m_refreshTimer.setInterval(5 * 60 * 1000);
    connect(&m_refreshTimer, &QTimer::timeout, this, &AntigravityBackend::refresh);
    m_refreshTimer.start();
    m_timeout.setSingleShot(true);
    m_timeout.setInterval(45000);
    connect(&m_timeout, &QTimer::timeout, this, [this]() {
        m_processFailure = QStringLiteral("查询超时，请检查 agy 登录和网络连接。");
        if (m_process) m_process->kill();
    });
    publish();
    QTimer::singleShot(0, this, &AntigravityBackend::refresh);
}

AntigravityBackend::~AntigravityBackend() {
    if (m_process) {
        m_process->disconnect(this);
        m_process->kill();
        m_process->waitForFinished(1000);
    }
}

void AntigravityBackend::refresh() {
    if (m_process) return;
    if (!m_directory.isValid() || !QFileInfo(m_directory.filePath("xdg-open")).isExecutable() ||
        !QFileInfo(m_directory.filePath("open")).isExecutable()) return;
    if (m_executable.isEmpty()) {
        m_error = QStringLiteral("未找到 agy，请安装 Antigravity CLI 并登录。");
        publish();
        return;
    }
    m_buffer.clear();
    m_processFailure.clear();
    auto *process = new QProcess(this);
    m_process = process;
    process->setWorkingDirectory(m_directory.path());
    auto environment = QProcessEnvironment::systemEnvironment();
    environment.insert(QStringLiteral("AGY_CLI_DISABLE_AUTO_UPDATE"), QStringLiteral("true"));
    environment.insert(QStringLiteral("BROWSER"), m_directory.filePath("xdg-open"));
    environment.insert(QStringLiteral("PATH"), m_directory.path() + ':' + environment.value(QStringLiteral("PATH")));
    process->setProcessEnvironment(environment);
    process->setStandardErrorFile(QProcess::nullDevice());
    connect(process, &QProcess::readyReadStandardOutput, this, &AntigravityBackend::readOutput);
    connect(process, &QProcess::errorOccurred, this, [this, process](QProcess::ProcessError error) {
        if (error != QProcess::FailedToStart) return;
        m_timeout.stop();
        m_error = QStringLiteral("无法启动 agy，请检查安装及 OMARCHY_AGY_BIN。");
        m_process = nullptr;
        process->deleteLater();
        publish();
    });
    connect(process, &QProcess::finished, this, [this, process](int code, QProcess::ExitStatus status) {
        m_timeout.stop();
        readOutput();
        const auto quotas = Antigravity::parseReport(QJsonDocument::fromJson(m_buffer).object());
        if (m_processFailure.isEmpty() && status == QProcess::NormalExit && code == 0 && quotas) {
            m_quotas = *quotas;
            m_updated = QDateTime::currentDateTime();
            m_error.clear();
        } else {
            m_error = m_processFailure.isEmpty() ? QStringLiteral("agy 额度查询失败，请在终端运行 agy usage --json 检查登录与网络。") : m_processFailure;
        }
        m_process = nullptr;
        process->deleteLater();
        publish();
    });
    m_timeout.start();
    process->start(m_executable, {QStringLiteral("usage"), QStringLiteral("--json")});
}

void AntigravityBackend::readOutput() {
    if (!m_process) return;
    const QByteArray chunk = m_process->readAllStandardOutput();
    if (!m_processFailure.isEmpty()) return;
    if (m_buffer.size() + chunk.size() > 1024 * 1024) {
        m_processFailure = QStringLiteral("agy 额度报告过大。");
        m_buffer.clear();
        m_process->kill();
    } else m_buffer += chunk;
}

void AntigravityBackend::publish() {
    for (auto it = m_quotas.constBegin(); it != m_quotas.constEnd(); ++it) {
        const auto &quota = it.value();
        QString tooltip = quota.tooltip;
        QStringList classes;
        if (!quota.available()) {
            classes << QStringLiteral("unavailable");
            tooltip = QStringLiteral("未返回该模型组的有效额度。");
        }
        if (!m_error.isEmpty()) {
            if (quota.available()) classes << QStringLiteral("stale");
            tooltip += "\n\n" + m_error;
        }
        if (m_updated.isValid()) tooltip += QStringLiteral("\n\n更新于 %1").arg(m_updated.toString("MM-dd HH:mm:ss"));
        tooltip += QStringLiteral("\n每 5 分钟刷新 · 中键手动刷新");
        QJsonObject output = QJsonDocument::fromJson(Ipc::makeBarLine(quota.title, tooltip.toHtmlEscaped(), classes)).object();
        output.insert("fiveHourRemaining", quota.fiveHourRemaining);
        output.insert("details", tooltip.trimmed());
        output.insert("windows", quota.windows);
        output.insert("panelDetails", quota.available() ? tooltip.mid(quota.tooltip.size()).trimmed() : tooltip.trimmed());
        output.insert("weeklyRemaining", quota.weeklyRemaining);
        const QByteArray line = QJsonDocument(output).toJson(QJsonDocument::Compact) + '\n';
        if (line != m_lines.value(it.key())) {
            m_lines[it.key()] = line;
            emit barLineChanged(it.key(), line);
        }
    }
}
