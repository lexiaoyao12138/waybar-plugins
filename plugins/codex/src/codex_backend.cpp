#include "codex_backend.h"
#include "ipc_common.h"

#include <QFileInfo>

CodexBackend::CodexBackend(QObject *parent, const QString &executable)
    : QObject(parent), m_executable(executable) {
    if (m_executable.isEmpty()) m_executable = qEnvironmentVariable("OMARCHY_CODEX_BIN");
    if (m_executable.isEmpty()) m_executable = QStandardPaths::findExecutable(QStringLiteral("codex"));
    if (m_executable.isEmpty()) {
        const QString local = QDir::homePath() + QStringLiteral("/.local/bin/codex");
        if (QFileInfo(local).isExecutable()) m_executable = local;
    }
    m_refreshTimer.setInterval(5 * 60 * 1000);
    connect(&m_refreshTimer, &QTimer::timeout, this, &CodexBackend::refresh);
    m_refreshTimer.start();
    m_timeout.setSingleShot(true);
    m_timeout.setInterval(30000);
    connect(&m_timeout, &QTimer::timeout, this, [this]() {
        finishRead(QStringLiteral("查询超时，请检查 Codex 登录和网络连接。"));
    });
    publish();
    QTimer::singleShot(0, this, &CodexBackend::refresh);
}

CodexBackend::~CodexBackend() {
    if (m_process) {
        m_process->disconnect(this);
        m_process->kill();
        m_process->waitForFinished(1000);
    }
}

void CodexBackend::refresh() {
    if (m_process) return;
    if (m_executable.isEmpty()) {
        m_error = QStringLiteral("未找到 codex。请安装 Codex CLI 并使用 ChatGPT 账户登录。" );
        publish();
        return;
    }
    m_finished = false;
    m_initialized = false;
    m_buffer.clear();
    auto *process = new QProcess(this);
    m_process = process;
    process->setWorkingDirectory(QDir::homePath());
    // Codex owns authentication. Never read auth.json or log server output.
    process->setStandardErrorFile(QProcess::nullDevice());
    connect(process, &QProcess::started, this, [this]() {
        send({{"id", 1}, {"method", "initialize"},
              {"params", QJsonObject{{"clientInfo", QJsonObject{{"name", "omarchy_waybar"}, {"version", "0.1.0"}}}}}});
    });
    connect(process, &QProcess::readyReadStandardOutput, this, &CodexBackend::readOutput);
    connect(process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
        if (!m_finished && error == QProcess::FailedToStart) {
            finishRead(QStringLiteral("无法启动 codex app-server，请检查 CLI 安装及 OMARCHY_CODEX_BIN。"));
            if (m_process) { m_process->deleteLater(); m_process = nullptr; }
        }
    });
    connect(process, &QProcess::finished, this, [this, process]() {
        readOutput();
        if (!m_finished) finishRead(QStringLiteral("Codex 在返回额度前退出，请检查 CLI 配置及登录状态。"));
        m_process = nullptr;
        process->deleteLater();
    });
    m_timeout.start();
    process->start(m_executable, {QStringLiteral("app-server"), QStringLiteral("--listen"), QStringLiteral("stdio://")});
}

void CodexBackend::send(const QJsonObject &request) {
    if (m_process) m_process->write(QJsonDocument(request).toJson(QJsonDocument::Compact) + '\n');
}

void CodexBackend::readOutput() {
    if (!m_process || m_finished) return;
    m_buffer += m_process->readAllStandardOutput();
    if (m_buffer.size() > 1024 * 1024) {
        finishRead(QStringLiteral("Codex 返回的数据过大。"));
        return;
    }
    int newline;
    while (!m_finished && (newline = m_buffer.indexOf('\n')) >= 0) {
        const QByteArray line = m_buffer.left(newline);
        m_buffer.remove(0, newline + 1);
        const QJsonObject message = QJsonDocument::fromJson(line).object();
        if (!message.value("id").isDouble()) continue;
        const int id = message.value("id").toInt();
        if ((!m_initialized && id != 1) || (m_initialized && id != 2)) continue;
        if (message.contains("error")) {
            // Do not expose raw backend errors, which may contain account details.
            finishRead(QStringLiteral("Codex 额度接口查询失败，请确认已使用 ChatGPT 登录，且当前提供商支持套餐额度查询。"));
            return;
        }
        if (!message.value("result").isObject()) {
            finishRead(QStringLiteral("Codex 额度接口返回格式异常。"));
            return;
        }
        if (id == 1) {
            m_initialized = true;
            send({{"method", "initialized"}});
            send({{"id", 2}, {"method", "account/rateLimits/read"}});
        } else {
            m_quota = Codex::parseQuota(message.value("result").toObject());
            m_updated = QDateTime::currentDateTime();
            finishRead();
        }
    }
}

void CodexBackend::finishRead(const QString &error) {
    if (m_finished) return;
    m_finished = true;
    m_timeout.stop();
    m_error = error;
    publish();
    if (m_process && m_process->state() != QProcess::NotRunning) {
        m_process->closeWriteChannel();
        const QPointer<QProcess> process = m_process;
        QTimer::singleShot(1000, this, [process]() {
            if (process && process->state() != QProcess::NotRunning) process->kill();
        });
    }
}

void CodexBackend::publish() {
    QStringList classes = m_quota.classes;
    QString tooltip = m_quota.tooltip;
    if (!m_quota.available) classes << QStringLiteral("unavailable");
    if (!m_error.isEmpty()) {
        if (m_quota.available) classes << QStringLiteral("stale");
        tooltip += QStringLiteral("\n\n%1").arg(m_error);
    }
    if (m_updated.isValid()) tooltip += QStringLiteral("\n\n更新于 %1").arg(m_updated.toString("MM-dd HH:mm:ss"));
    tooltip += QStringLiteral("\n每 5 分钟刷新 · 中键手动刷新");
    const QString text = m_quota.text.isEmpty() ? QStringLiteral("Codex --") : m_quota.text;
    QJsonObject output = QJsonDocument::fromJson(Ipc::makeBarLine(text, tooltip.trimmed().toHtmlEscaped(), classes)).object();
    output.insert("fiveHourRemaining", m_quota.fiveHourRemaining);
    output.insert("details", tooltip.trimmed());
    output.insert("windows", m_quota.windows);
    output.insert("panelDetails", (m_quota.notes + tooltip.mid(m_quota.tooltip.size())).trimmed());
    output.insert("weeklyRemaining", m_quota.weeklyRemaining);
    const QByteArray line = QJsonDocument(output).toJson(QJsonDocument::Compact) + '\n';
    if (line != m_barLine) {
        m_barLine = line;
        emit barLineChanged(line);
    }
}
