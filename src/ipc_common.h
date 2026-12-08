#pragma once

#include <QByteArray>
#include <QDir>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStandardPaths>
#include <QString>
#include <QStringList>

namespace Ipc {

inline QString socketPath() {
    QString runtimeDir = qEnvironmentVariable("XDG_RUNTIME_DIR");
    if (runtimeDir.isEmpty()) {
        runtimeDir = QStandardPaths::writableLocation(QStandardPaths::RuntimeLocation);
    }
    if (runtimeDir.isEmpty()) {
        runtimeDir = QDir::tempPath();
    }
    return QDir(runtimeDir).filePath(QStringLiteral("omarchy-waybar.sock"));
}

inline QByteArray makeBarLine(const QString &text, const QString &tooltip, const QStringList &classes,
                              const QString &alt = QString()) {
    QJsonObject obj;
    obj.insert(QStringLiteral("text"), text);
    obj.insert(QStringLiteral("tooltip"), tooltip);
    if (!alt.isEmpty()) obj.insert(QStringLiteral("alt"), alt);
    QJsonArray clsArr;
    for (const QString &c : classes) {
        if (!c.isEmpty()) {
            clsArr.append(c);
        }
    }
    obj.insert(QStringLiteral("class"), clsArr);
    QByteArray out = QJsonDocument(obj).toJson(QJsonDocument::Compact);
    out.append('\n');
    return out;
}

} // namespace Ipc
