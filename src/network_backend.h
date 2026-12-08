#pragma once

#include <QByteArray>
#include <QHash>
#include <QList>
#include <QObject>
#include <QProcess>
#include <QString>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

class NetworkBackend : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool networkManagerAvailable READ networkManagerAvailable NOTIFY stateChanged)
    Q_PROPERTY(bool wifiStationAvailable READ wifiStationAvailable NOTIFY stateChanged)
    Q_PROPERTY(bool wifiEnabled READ wifiEnabled NOTIFY stateChanged)
    Q_PROPERTY(QString kind READ kind NOTIFY stateChanged)
    Q_PROPERTY(QString connectivity READ connectivity NOTIFY stateChanged)
    Q_PROPERTY(bool hasCaptivePortal READ hasCaptivePortal NOTIFY stateChanged)
    Q_PROPERTY(bool restricted READ restricted NOTIFY stateChanged)
    Q_PROPERTY(QString icon READ icon NOTIFY stateChanged)
    Q_PROPERTY(QString connectedSsid READ connectedSsid NOTIFY stateChanged)
    Q_PROPERTY(int signalStrength READ signalStrength NOTIFY stateChanged)

    Q_PROPERTY(QVariantMap info READ info NOTIFY detailsChanged)
    Q_PROPERTY(bool hasTransferStats READ hasTransferStats NOTIFY detailsChanged)
    Q_PROPERTY(double downloadRate READ downloadRate NOTIFY detailsChanged)
    Q_PROPERTY(double uploadRate READ uploadRate NOTIFY detailsChanged)
    Q_PROPERTY(bool hasInternetPing READ hasInternetPing NOTIFY detailsChanged)
    Q_PROPERTY(double internetPingLatency READ internetPingLatency NOTIFY detailsChanged)
    Q_PROPERTY(int internetPingPacketLoss READ internetPingPacketLoss NOTIFY detailsChanged)

    Q_PROPERTY(QVariantList wifiNetworks READ wifiNetworks NOTIFY wifiListChanged)
    Q_PROPERTY(bool scanning READ scanning NOTIFY wifiListChanged)
    Q_PROPERTY(QString actionSsid READ actionSsid NOTIFY actionChanged)
    Q_PROPERTY(QString actionKind READ actionKind NOTIFY actionChanged)
    Q_PROPERTY(QString failureSsid READ failureSsid NOTIFY actionChanged)
    Q_PROPERTY(QString failureReason READ failureReason NOTIFY actionChanged)
    Q_PROPERTY(QString passwordSsid READ passwordSsid NOTIFY actionChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY actionChanged)

public:
    explicit NetworkBackend(QObject *parent = nullptr);
    ~NetworkBackend() override;

    bool networkManagerAvailable() const { return m_nmAvailable; }
    bool wifiStationAvailable() const { return m_wifiStationAvailable; }
    bool wifiEnabled() const { return m_wifiEnabled; }
    QString kind() const { return m_kind; }
    QString connectivity() const { return m_connectivity; }
    bool hasCaptivePortal() const { return m_connectivity == QStringLiteral("portal"); }
    bool restricted() const { return hasCaptivePortal() || m_connectivity == QStringLiteral("limited"); }
    QString icon() const { return m_icon; }
    QString connectedSsid() const { return m_connectedSsid; }
    int signalStrength() const { return m_signalStrength; }

    QVariantMap info() const { return m_info; }
    bool hasTransferStats() const { return m_info.contains(QStringLiteral("rx_bytes")); }
    double downloadRate() const { return m_downloadRate; }
    double uploadRate() const { return m_uploadRate; }
    bool hasInternetPing() const;
    double internetPingLatency() const { return m_internetPingLatency; }
    int internetPingPacketLoss() const { return m_internetPingPacketLoss; }

    QVariantList wifiNetworks() const { return m_wifiNetworks; }
    bool scanning() const { return m_scanning; }
    QString actionSsid() const { return m_actionSsid; }
    QString actionKind() const { return m_actionKind; }
    QString failureSsid() const { return m_failureSsid; }
    QString failureReason() const { return m_failureReason; }
    QString passwordSsid() const { return m_passwordSsid; }
    bool busy() const { return !m_actionKind.isEmpty(); }

    void setPanelOpen(bool open);
    QByteArray currentBarLine() const { return m_barLine; }

    Q_INVOKABLE void refresh(bool scanWifi = false);
    Q_INVOKABLE void toggleWifi();
    Q_INVOKABLE void openCaptivePortal();
    Q_INVOKABLE void checkConnectivity();
    Q_INVOKABLE void connectKnownOrOpen(const QString &ssid);
    Q_INVOKABLE void connectWithPassphrase(const QString &ssid, const QString &passphrase);
    Q_INVOKABLE void connectEnterprise(const QString &ssid, const QString &identity, const QString &passphrase);
    Q_INVOKABLE void disconnectWifi();
    Q_INVOKABLE void forgetNetwork(const QString &ssid);
    Q_INVOKABLE void openPasswordPrompt(const QString &ssid);
    Q_INVOKABLE void cancelPasswordPrompt();

signals:
    void stateChanged();
    void detailsChanged();
    void wifiListChanged();
    void actionChanged();
    void barLineChanged(const QByteArray &line);

private slots:
    void onMonitorReadyRead();
    void onMonitorFinished(int, QProcess::ExitStatus);
    void onSummaryFinished(int, QProcess::ExitStatus);
    void onDetailsFinished(int, QProcess::ExitStatus);
    void onWifiListFinished(int, QProcess::ExitStatus);
    void onRescanFinished(int, QProcess::ExitStatus);
    void onActionFinished(int exitCode, QProcess::ExitStatus);
    void onActionTimeout();

private:
    void startMonitor();
    void refreshSummary();
    void pollDetails();
    void readWifiList();
    void startRescan();
    void queryNmDbusProperties();
    void updateBarLine();
    void resetLiveMetrics();

    static QString wifiIconFor(int strength);
    static QString connectionIconFor(const QString &kind, int strength, const QString &connectivity);
    static QProcessEnvironment utf8Env();

    QProcess *m_monProc = nullptr;
    QProcess *m_summaryProc = nullptr;
    QProcess *m_detailsProc = nullptr;
    QProcess *m_wifiListProc = nullptr;
    QProcess *m_rescanProc = nullptr;
    QProcess *m_actionProc = nullptr;

    QTimer m_monDebounceTimer;
    QTimer m_monRestartTimer;
    QTimer m_detailsTimer;
    QTimer m_portalPollTimer;
    QTimer m_actionTimeoutTimer;

    bool m_panelOpen = false;
    bool m_summaryQueued = false;
    bool m_wifiListQueued = false;

    bool m_nmAvailable = false;
    bool m_wifiStationAvailable = false;
    bool m_wifiEnabled = true;
    QString m_kind = QStringLiteral("disconnected");
    QString m_connectivity = QStringLiteral("unknown");
    QString m_icon = QStringLiteral("󰤮");
    QString m_wifiDevice;
    QString m_connectedSsid;
    QString m_summaryIp;
    int m_signalStrength = -1;

    QVariantMap m_info;
    QString m_prevIface;
    double m_prevRxBytes = 0.0;
    double m_prevTxBytes = 0.0;
    double m_prevSampleSec = 0.0;
    double m_downloadRate = 0.0;
    double m_uploadRate = 0.0;

    QString m_pingIface;
    QList<double> m_internetPingSamples; // -1.0 means timeout/lost
    double m_internetPingLatency = -1.0;
    int m_internetPingPacketLoss = 0;

    QHash<QString, QString> m_knownProfileUuids;
    QVariantList m_wifiNetworks;
    bool m_scanning = false;

    QString m_actionSsid;
    QString m_actionKind;
    bool m_actionUsedPrompt = false;
    QString m_failureSsid;
    QString m_failureReason;
    QString m_passwordSsid;

    QByteArray m_barLine;
};
