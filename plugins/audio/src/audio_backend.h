#pragma once

#include <QByteArray>
#include <QDateTime>
#include <QHash>
#include <QObject>
#include <QProcess>
#include <QString>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

class AudioBackend : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool hasOutput READ hasOutput NOTIFY audioChanged)
    Q_PROPERTY(bool hasInput READ hasInput NOTIFY audioChanged)
    Q_PROPERTY(bool anyAudible READ anyAudible NOTIFY audioChanged)
    Q_PROPERTY(double outputVolume READ outputVolume NOTIFY audioChanged)
    Q_PROPERTY(bool outputMuted READ outputMuted NOTIFY audioChanged)
    Q_PROPERTY(QString outputIcon READ outputIcon NOTIFY audioChanged)
    Q_PROPERTY(QString outputDeviceLabel READ outputDeviceLabel NOTIFY audioChanged)
    Q_PROPERTY(double inputVolume READ inputVolume NOTIFY audioChanged)
    Q_PROPERTY(bool inputMuted READ inputMuted NOTIFY audioChanged)
    Q_PROPERTY(QVariantList sinks READ sinks NOTIFY audioChanged)
    Q_PROPERTY(QVariantList sources READ sources NOTIFY audioChanged)
    Q_PROPERTY(QVariantList streams READ streams NOTIFY audioChanged)

public:
    explicit AudioBackend(QObject *parent = nullptr);
    ~AudioBackend() override;

    bool hasOutput() const { return m_hasOutput; }
    bool hasInput() const { return m_hasInput; }
    bool anyAudible() const { return (m_hasOutput && !m_outputMuted) || (m_hasInput && !m_inputMuted); }
    double outputVolume() const { return m_outputVolume; }
    bool outputMuted() const { return m_outputMuted; }
    QString outputIcon() const { return m_outputIcon; }
    QString outputDeviceLabel() const { return m_outputDeviceLabel; }
    double inputVolume() const { return m_inputVolume; }
    bool inputMuted() const { return m_inputMuted; }
    QVariantList sinks() const { return m_sinks; }
    QVariantList sources() const { return m_sources; }
    QVariantList streams() const { return m_streams; }

    void setPanelOpen(bool open);
    QByteArray currentBarLine() const { return m_barLine; }

    Q_INVOKABLE void refresh();
    Q_INVOKABLE void setOutputVolume(double v);
    Q_INVOKABLE void stepOutputVolume(double delta);
    Q_INVOKABLE void toggleOutputMute();
    Q_INVOKABLE void setInputVolume(double v);
    Q_INVOKABLE void toggleInputMute();
    Q_INVOKABLE void toggleAllMuted();
    Q_INVOKABLE void setDefaultSink(const QString &sinkName);
    Q_INVOKABLE void setDefaultSource(const QString &sourceName);
    Q_INVOKABLE void setStreamVolume(int id, double v);
    Q_INVOKABLE void toggleStreamMute(int id);

signals:
    void audioChanged();
    void barLineChanged(const QByteArray &line);

private slots:
    void onSubscribeReadyRead();
    void onSubscribeFinished(int, QProcess::ExitStatus);
    void onRefreshFinished(int exitCode, QProcess::ExitStatus exitStatus);
    void flushOutputVolume();
    void flushInputVolume();
    void flushStreamVolumes();

private:
    struct MprisInfo {
        QString label;
        QString dbusName;
        bool playing = false;
        bool canPlay = false;
    };

    void startSubscribe();
    void scheduleRefresh();
    void parseSnapshot(const QByteArray &raw);
    QList<MprisInfo> queryMprisPlayers() const;
    QString resolveEasyEffectsLink() const;
    void updateBarLine();

    static double parseVolumeMap(const QJsonObject &volObj);
    static bool checkPortsAvailable(const QJsonArray &ports);
    static QString friendlyDeviceLabel(const QString &text);
    static bool isHeadphoneProps(const QString &name, const QString &desc, const QJsonObject &props);
    static QString sinkGlyphFor(const QString &name, const QString &desc, const QJsonObject &props);
    static QString sourceGlyphFor(const QString &name, const QString &desc, const QJsonObject &props);
    static QString outputMoodName(double volume, bool muted);
    static QProcessEnvironment utf8Env();

    QProcess *m_subProc = nullptr;
    QProcess *m_refreshProc = nullptr;
    bool m_refreshQueued = false;
    QTimer m_debounceTimer;
    QTimer m_subRestartTimer;

    QTimer m_outVolTimer;
    double m_pendingOutVol = -1.0;
    qint64 m_lastOutWriteMs = 0;

    QTimer m_inVolTimer;
    double m_pendingInVol = -1.0;
    qint64 m_lastInWriteMs = 0;

    QTimer m_streamVolTimer;
    QHash<int, double> m_pendingStreamVols;
    QHash<int, qint64> m_lastStreamWriteMs;

    bool m_panelOpen = false;
    bool m_hasOutput = false;
    bool m_hasInput = false;
    double m_outputVolume = 0.0;
    bool m_outputMuted = false;
    bool m_outputIsHeadphone = false;
    QString m_outputIcon = QStringLiteral("");
    QString m_outputDeviceLabel;
    QString m_defaultSinkName;
    QString m_volumeSinkName;

    double m_inputVolume = 0.0;
    bool m_inputMuted = false;
    QString m_defaultSourceName;

    QVariantList m_sinks;
    QVariantList m_sources;
    QVariantList m_streams;
    QByteArray m_barLine;
};
