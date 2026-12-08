#pragma once

#include "weather_model.h"
#include <QFileSystemWatcher>
#include <QNetworkAccessManager>
#include <QNetworkReply>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QTimer>
#include <QVariantList>
#include <functional>

class WeatherBackend : public QObject {
    Q_OBJECT
    Q_PROPERTY(bool hasWeather READ hasWeather NOTIFY stateChanged)
    Q_PROPERTY(bool loading READ loading NOTIFY stateChanged)
    Q_PROPERTY(bool autoLocation READ autoLocation NOTIFY stateChanged)
    Q_PROPERTY(bool imperial READ imperial NOTIFY stateChanged)
    Q_PROPERTY(QString location READ location NOTIFY stateChanged)
    Q_PROPERTY(QString icon READ icon NOTIFY stateChanged)
    Q_PROPERTY(QString temperature READ temperature NOTIFY stateChanged)
    Q_PROPERTY(QString feelsLike READ feelsLike NOTIFY stateChanged)
    Q_PROPERTY(QString wind READ wind NOTIFY stateChanged)
    Q_PROPERTY(QString humidity READ humidity NOTIFY stateChanged)
    Q_PROPERTY(QString description READ description NOTIFY stateChanged)
    Q_PROPERTY(QString status READ status NOTIFY stateChanged)
    Q_PROPERTY(QString error READ error NOTIFY stateChanged)
    Q_PROPERTY(QVariantList forecastDays READ forecastDays NOTIFY stateChanged)
    Q_PROPERTY(QVariantList suggestions READ suggestions NOTIFY suggestionsChanged)
    Q_PROPERTY(bool searching READ searching NOTIFY suggestionsChanged)
    Q_PROPERTY(QString searchError READ searchError NOTIFY suggestionsChanged)

public:
    explicit WeatherBackend(QObject *parent = nullptr, QNetworkAccessManager *network = nullptr);
    bool hasWeather() const { return m_report.has_value(); }
    bool loading() const { return m_loading; }
    bool autoLocation() const { return m_configured.isEmpty(); }
    bool imperial() const { return m_imperial; }
    QString location() const;
    QString icon() const { return m_report ? m_report->icon : QStringLiteral(""); }
    QString temperature() const;
    QString feelsLike() const;
    QString wind() const;
    QString humidity() const;
    QString description() const { return m_report ? m_report->description : QString(); }
    QString status() const;
    QString error() const { return m_error; }
    QVariantList forecastDays() const;
    QVariantList suggestions() const { return m_suggestions; }
    bool searching() const { return m_searching; }
    QString searchError() const { return m_searchError; }
    QByteArray currentBarLine() const { return m_barLine; }

    Q_INVOKABLE void refresh();
    Q_INVOKABLE void search(const QString &query);
    Q_INVOKABLE void cancelSearch();
    Q_INVOKABLE void selectSuggestion(int index);
    Q_INVOKABLE void setNamedLocation(const QString &name);
    Q_INVOKABLE void useAutoLocation();
    Q_INVOKABLE void toggleUnit();
    Q_INVOKABLE void notifyStatus();
    void setPanelOpen(bool open);

signals:
    void stateChanged();
    void suggestionsChanged();
    void barLineChanged(const QByteArray &line);
    void locationCommitted();

private:
    using Response = std::function<void(const QJsonObject &, const QString &)>;
    void get(const QUrl &url, int timeout, Response callback);
    void fetchWeather();
    void fetchOpenMeteo(bool allowFallback = true);
    void fetchWttr();
    void acceptReport(Weather::Report report);
    void fail(const QString &error);
    void publish();
    void startSearch();
    void reloadLocation();
    bool saveLocation(const QVariantMap &location);
    bool savePreferences();
    void changeLocation(const QVariantMap &location);
    static bool hasCoordinates(const QVariantMap &location);

    QNetworkAccessManager *m_network;
    QSet<QNetworkReply *> m_pending;
    QPointer<QNetworkReply> m_searchReply;
    QFileSystemWatcher m_locationWatcher;
    QTimer m_refreshTimer;
    QTimer m_retryTimer;
    QTimer m_searchTimer;
    QVariantMap m_configured;
    QVariantMap m_effective;
    std::optional<Weather::Report> m_report;
    QDateTime m_updated;
    bool m_loading = false;
    bool m_imperial = false;
    bool m_searching = false;
    int m_generation = 0;
    int m_searchGeneration = 0;
    int m_retries = 0;
    int m_refreshMinutes = 15;
    QString m_locationFile;
    QString m_preferencesFile;
    QString m_query;
    QString m_error;
    QString m_searchError;
    QVariantList m_suggestions;
    QByteArray m_barLine;
};
