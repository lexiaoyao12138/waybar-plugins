#include "weather_backend.h"
#include "ipc_common.h"

#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QLocale>
#include <QNetworkRequest>
#include <QProcess>
#include <QSaveFile>
#include <QStandardPaths>
#include <QUrlQuery>
#include <cmath>

namespace {
QVariantMap readObject(const QString &path) {
    QFile file(path);
    return file.open(QIODevice::ReadOnly) ? QJsonDocument::fromJson(file.readAll()).object().toVariantMap() : QVariantMap();
}
bool writeObject(const QString &path, const QVariantMap &object) {
    if (!QDir().mkpath(QFileInfo(path).absolutePath())) return false;
    QSaveFile file(path);
    const QByteArray data = QJsonDocument(QJsonObject::fromVariantMap(object)).toJson();
    return file.open(QIODevice::WriteOnly) && file.write(data) == data.size() && file.commit();
}
QString pathIn(const char *variable, const QString &fallback, const QString &suffix) {
    return QDir(qEnvironmentVariable(variable, QDir::homePath() + fallback)).filePath(suffix);
}
QString display(double value, const QString &suffix) {
    return std::isfinite(value) ? QString::number(std::lround(value)) + suffix : QStringLiteral("—");
}
}

WeatherBackend::WeatherBackend(QObject *parent, QNetworkAccessManager *network)
    : QObject(parent), m_network(network ? network : new QNetworkAccessManager(this)) {
    m_locationFile = pathIn("XDG_STATE_HOME", QStringLiteral("/.local/state"), QStringLiteral("omarchy/settings/weather.json"));
    m_preferencesFile = pathIn("XDG_CONFIG_HOME", QStringLiteral("/.config"), QStringLiteral("omarchy-waybar/weather.json"));
    const auto preferences = readObject(m_preferencesFile);
    m_imperial = preferences.value(QStringLiteral("unit"), QStringLiteral("metric")) == QStringLiteral("imperial");
    m_refreshMinutes = qBound(1, preferences.value(QStringLiteral("refreshMinutes"), 15).toInt(), 1440);
    m_configured = readObject(m_locationFile);
    m_effective = m_configured;

    m_refreshTimer.setInterval(m_refreshMinutes * 60000);
    connect(&m_refreshTimer, &QTimer::timeout, this, &WeatherBackend::refresh);
    m_refreshTimer.start();
    m_retryTimer.setSingleShot(true);
    m_retryTimer.setInterval(2500);
    connect(&m_retryTimer, &QTimer::timeout, this, [this]() {
        if (m_loading) return;
        m_loading = true;
        publish();
        fetchWeather();
    });
    m_searchTimer.setSingleShot(true);
    m_searchTimer.setInterval(300);
    connect(&m_searchTimer, &QTimer::timeout, this, &WeatherBackend::startSearch);
    const QString directory = QFileInfo(m_locationFile).absolutePath();
    if (QDir().mkpath(directory)) m_locationWatcher.addPath(directory);
    connect(&m_locationWatcher, &QFileSystemWatcher::directoryChanged, this, [this]() { reloadLocation(); });
    publish();
    QTimer::singleShot(0, this, &WeatherBackend::refresh);
}

bool WeatherBackend::hasCoordinates(const QVariantMap &location) {
    bool latOk = false, lonOk = false;
    const double lat = location.value(QStringLiteral("latitude")).toDouble(&latOk);
    const double lon = location.value(QStringLiteral("longitude")).toDouble(&lonOk);
    return latOk && lonOk && std::isfinite(lat) && std::isfinite(lon) && lat >= -90 && lat <= 90 && lon >= -180 && lon <= 180;
}

QString WeatherBackend::location() const {
    if (m_report && !m_report->place.isEmpty()) return m_report->place;
    return m_effective.value(QStringLiteral("name"), QStringLiteral("自动定位")).toString();
}
QString WeatherBackend::temperature() const { return m_report ? Weather::temperature(m_report->temperature, m_imperial) : QStringLiteral("—"); }
QString WeatherBackend::feelsLike() const { return m_report ? Weather::temperature(m_report->feelsLike, m_imperial) : QStringLiteral("—"); }
QString WeatherBackend::wind() const { return m_report ? display(m_report->windKmph * (m_imperial ? 0.621371 : 1), m_imperial ? QStringLiteral(" mph") : QStringLiteral(" km/h")) : QStringLiteral("—"); }
QString WeatherBackend::humidity() const { return m_report ? display(m_report->humidity, QStringLiteral("%")) : QStringLiteral("—"); }
QString WeatherBackend::status() const {
    if (m_loading) return QStringLiteral("正在更新天气…");
    if (!m_error.isEmpty()) return m_report ? QStringLiteral("更新失败，显示上次天气") : QStringLiteral("暂时无法获取天气，请重试或选择城市");
    return m_report ? QStringLiteral("更新于 %1 · %2").arg(m_updated.toString(QStringLiteral("HH:mm")), m_report->source) : QStringLiteral("正在获取预报…");
}
QVariantList WeatherBackend::forecastDays() const {
    QVariantList result;
    if (!m_report) return result;
    const QLocale chinese(QLocale::Chinese, QLocale::China);
    for (const auto &day : m_report->days) {
        result.append(QVariantMap{{QStringLiteral("day"), chinese.toString(day.date, QStringLiteral("dddd"))},
            {QStringLiteral("date"), day.date.toString(QStringLiteral("MM-dd"))},
            {QStringLiteral("icon"), day.icon},
            {QStringLiteral("maximum"), Weather::temperature(day.maximum, m_imperial, false)},
            {QStringLiteral("minimum"), Weather::temperature(day.minimum, m_imperial, false)}});
    }
    return result;
}

void WeatherBackend::publish() {
    emit stateChanged();
    QStringList classes;
    if (!m_report) classes << QStringLiteral("unavailable");
    if (!m_error.isEmpty()) classes << QStringLiteral("stale");
    const QString tooltip = m_report ? QStringLiteral("%1 · %2 %3\n体感 %4 · 风 %5 · 湿度 %6\n%7").arg(location(), description(), temperature(), feelsLike(), wind(), humidity(), status()) : status();
    const auto line = Ipc::makeBarLine(icon(), tooltip, classes, temperature());
    if (line != m_barLine) { m_barLine = line; emit barLineChanged(line); }
}

void WeatherBackend::get(const QUrl &url, int timeout, Response callback) {
    QNetworkRequest request(url);
    request.setTransferTimeout(timeout);
    request.setHeader(QNetworkRequest::UserAgentHeader, QStringLiteral("omarchy-waybar/1.0"));
    auto *reply = m_network->get(request);
    m_pending.insert(reply);
    QTimer::singleShot(timeout, reply, [reply]() { if (!reply->isFinished()) reply->abort(); });
    const int generation = m_generation;
    connect(reply, &QNetworkReply::finished, this, [this, reply, generation, callback = std::move(callback)]() {
        m_pending.remove(reply);
        const auto data = reply->readAll();
        const QString networkError = reply->error() == QNetworkReply::NoError ? QString() : reply->errorString();
        reply->deleteLater();
        if (generation != m_generation) return;
        QJsonParseError parseError;
        const auto document = QJsonDocument::fromJson(data, &parseError);
        const QString error = !networkError.isEmpty() ? networkError : (parseError.error != QJsonParseError::NoError || !document.isObject() ? QStringLiteral("天气响应格式无效") : QString());
        callback(document.object(), error);
    });
}

void WeatherBackend::refresh() {
    if (m_loading) return;
    m_retryTimer.stop();
    m_retries = 0;
    m_loading = true;
    m_error.clear();
    publish();
    if (!autoLocation()) { m_effective = m_configured; fetchWeather(); return; }
    get(QUrl(QStringLiteral("https://geo.omarchy.org/")), 4000, [this](const QJsonObject &object, const QString &) {
        const auto detected = object.toVariantMap();
        if (hasCoordinates(detected)) m_effective = detected;
        fetchWeather();
    });
}

void WeatherBackend::fetchWeather() {
    if (hasCoordinates(m_effective)) fetchOpenMeteo();
    else fetchWttr();
}

void WeatherBackend::fetchOpenMeteo(bool allowFallback) {
    QUrl url(QStringLiteral("https://api.open-meteo.com/v1/forecast"));
    QUrlQuery query;
    query.addQueryItem(QStringLiteral("latitude"), m_effective.value(QStringLiteral("latitude")).toString());
    query.addQueryItem(QStringLiteral("longitude"), m_effective.value(QStringLiteral("longitude")).toString());
    query.addQueryItem(QStringLiteral("daily"), QStringLiteral("weather_code,temperature_2m_max,temperature_2m_min"));
    query.addQueryItem(QStringLiteral("current"), QStringLiteral("temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day"));
    query.addQueryItem(QStringLiteral("forecast_days"), QStringLiteral("4"));
    query.addQueryItem(QStringLiteral("timezone"), QStringLiteral("auto"));
    url.setQuery(query);
    get(url, 5000, [this, allowFallback](const QJsonObject &object, const QString &error) {
        auto report = error.isEmpty() ? Weather::parseOpenMeteo(object) : std::nullopt;
        if (report) { report->place = m_effective.value(QStringLiteral("name")).toString(); acceptReport(*report); }
        else if (allowFallback) fetchWttr();
        else { m_loading = false; publish(); }
    });
}

void WeatherBackend::fetchWttr() {
    QString query = m_effective.value(QStringLiteral("name")).toString();
    if (hasCoordinates(m_effective)) query = m_effective.value(QStringLiteral("latitude")).toString() + QStringLiteral(",") + m_effective.value(QStringLiteral("longitude")).toString();
    QUrl url(QStringLiteral("https://wttr.in/"));
    url.setPath(QStringLiteral("/") + query);
    url.setQuery(QStringLiteral("format=j1"));
    get(url, 10000, [this](const QJsonObject &object, const QString &error) {
        auto report = error.isEmpty() ? Weather::parseWttr(object) : std::nullopt;
        if (!report) { fail(error.isEmpty() ? QStringLiteral("天气数据不完整") : error); return; }
        const bool hadCoordinates = hasCoordinates(m_effective);
        if (!m_effective.value(QStringLiteral("name")).toString().isEmpty()) report->place = m_effective.value(QStringLiteral("name")).toString();
        const auto area = object.value(QStringLiteral("nearest_area")).toArray().first().toObject().toVariantMap();
        if (!hadCoordinates && hasCoordinates(area)) {
            m_effective.insert(QStringLiteral("latitude"), area.value(QStringLiteral("latitude")));
            m_effective.insert(QStringLiteral("longitude"), area.value(QStringLiteral("longitude")));
            if (m_effective.value(QStringLiteral("name")).toString().isEmpty()) m_effective.insert(QStringLiteral("name"), report->place);
        }
        acceptReport(*report);
        if (!hadCoordinates && hasCoordinates(m_effective)) {
            m_loading = true;
            publish();
            fetchOpenMeteo(false);
        }
    });
}

void WeatherBackend::acceptReport(Weather::Report report) {
    m_report = std::move(report);
    m_updated = QDateTime::currentDateTime();
    m_error.clear();
    m_loading = false;
    m_retries = 0;
    m_retryTimer.stop();
    publish();
}
void WeatherBackend::fail(const QString &error) {
    m_error = error;
    m_loading = false;
    if (m_retries++ < 3) m_retryTimer.start();
    publish();
}
void WeatherBackend::setPanelOpen(bool open) { if (open) refresh(); }

void WeatherBackend::changeLocation(const QVariantMap &location) {
    ++m_generation;
    const auto pending = m_pending;
    for (auto *reply : pending) reply->abort();
    m_retryTimer.stop();
    m_configured = location;
    m_effective = location;
    // Never label an old city's report with the newly selected city.
    m_report.reset();
    m_loading = false;
    cancelSearch();
    publish();
    refresh();
}
bool WeatherBackend::saveLocation(const QVariantMap &location) {
    if (!writeObject(m_locationFile, location)) { m_error = QStringLiteral("无法保存城市设置"); publish(); return false; }
    changeLocation(location);
    emit locationCommitted();
    return true;
}
void WeatherBackend::reloadLocation() {
    const auto configured = readObject(m_locationFile);
    if (configured != m_configured) changeLocation(configured);
}
void WeatherBackend::setNamedLocation(const QString &name) {
    const QString trimmed = name.trimmed();
    if (trimmed.isEmpty()) useAutoLocation();
    else saveLocation({{QStringLiteral("name"), trimmed}});
}
void WeatherBackend::useAutoLocation() { saveLocation({}); }
void WeatherBackend::selectSuggestion(int index) {
    if (index < 0 || index >= m_suggestions.size()) return;
    const auto location = m_suggestions.at(index).toMap();
    saveLocation({{QStringLiteral("name"), location.value(QStringLiteral("name"))},
        {QStringLiteral("latitude"), location.value(QStringLiteral("latitude"))},
        {QStringLiteral("longitude"), location.value(QStringLiteral("longitude"))}});
}
bool WeatherBackend::savePreferences() {
    return writeObject(m_preferencesFile, {{QStringLiteral("unit"), m_imperial ? QStringLiteral("imperial") : QStringLiteral("metric")}, {QStringLiteral("refreshMinutes"), m_refreshMinutes}});
}
void WeatherBackend::toggleUnit() {
    m_imperial = !m_imperial;
    if (!savePreferences()) { m_imperial = !m_imperial; m_error = QStringLiteral("无法保存温度单位"); }
    publish();
}
void WeatherBackend::notifyStatus() {
    QProcess::startDetached(QStringLiteral("notify-send"), {QStringLiteral("天气 · ") + location(),
        hasWeather() ? QStringLiteral("%1 %2\n体感 %3 · 风 %4 · 湿度 %5").arg(description(), temperature(), feelsLike(), wind(), humidity()) : status()});
}

void WeatherBackend::search(const QString &query) {
    ++m_searchGeneration;
    if (m_searchReply) m_searchReply->abort();
    m_query = query.trimmed();
    m_suggestions.clear();
    m_searchError.clear();
    m_searching = m_query.size() >= 2;
    m_searchTimer.stop();
    if (m_searching) m_searchTimer.start();
    emit suggestionsChanged();
}
void WeatherBackend::cancelSearch() { search(QString()); }
void WeatherBackend::startSearch() {
    QUrl url(QStringLiteral("https://geocoding-api.open-meteo.com/v1/search"));
    QUrlQuery query;
    query.addQueryItem(QStringLiteral("name"), m_query);
    query.addQueryItem(QStringLiteral("count"), QStringLiteral("5"));
    query.addQueryItem(QStringLiteral("language"), QStringLiteral("zh"));
    query.addQueryItem(QStringLiteral("format"), QStringLiteral("json"));
    url.setQuery(query);
    QNetworkRequest request(url);
    request.setTransferTimeout(5000);
    auto *reply = m_network->get(request);
    m_searchReply = reply;
    QTimer::singleShot(5000, reply, [reply]() { if (!reply->isFinished()) reply->abort(); });
    const int generation = m_searchGeneration;
    connect(reply, &QNetworkReply::finished, this, [this, reply, generation]() {
        const auto raw = reply->readAll();
        const bool success = reply->error() == QNetworkReply::NoError;
        reply->deleteLater();
        if (generation != m_searchGeneration) return;
        m_searching = false;
        QJsonParseError parseError;
        const auto document = QJsonDocument::fromJson(raw, &parseError);
        if (!success || !document.isObject() || parseError.error != QJsonParseError::NoError) {
            m_searchError = QStringLiteral("搜索失败，请重试");
        } else {
            for (const auto &entry : document.object().value(QStringLiteral("results")).toArray()) {
                auto result = entry.toObject().toVariantMap();
                if (!hasCoordinates(result) || result.value(QStringLiteral("name")).toString().isEmpty()) continue;
                QStringList region;
                for (const auto &key : {QStringLiteral("admin1"), QStringLiteral("country")}) {
                    const QString value = result.value(key).toString();
                    if (!value.isEmpty()) region << value;
                }
                result.insert(QStringLiteral("description"), region.join(QStringLiteral(" · ")));
                m_suggestions.append(result);
                if (m_suggestions.size() == 5) break;
            }
            if (m_suggestions.isEmpty()) m_searchError = QStringLiteral("没有匹配城市，可尝试拼音或英文名");
        }
        emit suggestionsChanged();
    });
}
