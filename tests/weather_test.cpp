#include "weather_backend.h"
#include <QBuffer>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTest>
#include <QUrlQuery>
#include <cstring>

static const QByteArray meteo = R"({"current":{"time":"2026-12-08T12:00","temperature_2m":12.4,"apparent_temperature":10.7,"relative_humidity_2m":62,"wind_speed_10m":8.2,"weather_code":0,"is_day":1},"daily":{"time":["2026-12-08","2026-12-09","2026-12-10","2026-12-11"],"temperature_2m_max":[13,14,15,16],"temperature_2m_min":[4,5,6,7],"weather_code":[0,2,61,73]}})";
static const QByteArray wttr = R"({"current_condition":[{"temp_C":"9","FeelsLikeC":"7","windspeedKmph":"12","humidity":"70","weatherCode":"113","localObsDateTime":"2026-12-08 10:00 PM"}],"nearest_area":[{"areaName":[{"value":"Fallback City"}],"latitude":"31.2","longitude":"121.5"}],"weather":[{"date":"2026-12-08","astronomy":[{"sunrise":"06:30 AM","sunset":"05:00 PM"}]},{"date":"2026-12-09","mintempC":"3","maxtempC":"11","hourly":[{"time":"0","weatherCode":"113"},{"time":"1200","weatherCode":"308"}]}]})";

struct Fixture {
    QByteArray data;
    QNetworkReply::NetworkError error = QNetworkReply::NoError;
    int delay = 0;
};
class FakeReply : public QNetworkReply {
public:
    FakeReply(const QNetworkRequest &request, Fixture fixture, QObject *parent) : QNetworkReply(parent), m_data(fixture.data) {
        setRequest(request);
        setUrl(request.url());
        open(QIODevice::ReadOnly | QIODevice::Unbuffered);
        QTimer::singleShot(fixture.delay, this, [this, fixture]() {
            if (isFinished()) return;
            if (fixture.error != NoError) setError(fixture.error, QStringLiteral("simulated failure"));
            setFinished(true);
            emit readyRead();
            emit finished();
        });
    }
    void abort() override {
        if (isFinished()) return;
        setError(OperationCanceledError, QStringLiteral("cancelled"));
        setFinished(true);
        emit finished();
    }
    qint64 bytesAvailable() const override { return m_data.size() - m_position + QNetworkReply::bytesAvailable(); }
protected:
    qint64 readData(char *data, qint64 size) override {
        const qint64 length = qMin(size, m_data.size() - m_position);
        if (length <= 0) return -1;
        std::memcpy(data, m_data.constData() + m_position, length);
        m_position += length;
        return length;
    }
private:
    QByteArray m_data;
    qint64 m_position = 0;
};
class FakeNetwork : public QNetworkAccessManager {
public:
    QList<QUrl> requests;
    std::function<Fixture(const QUrl &)> respond = [](const QUrl &url) -> Fixture {
        if (url.host() == QStringLiteral("geo.omarchy.org")) return {R"({"name":"上海","latitude":31.2,"longitude":121.5})"};
        if (url.host() == QStringLiteral("api.open-meteo.com")) return {meteo};
        if (url.host() == QStringLiteral("wttr.in")) return {wttr};
        return {R"({"results":[{"name":"北京","latitude":39.9,"longitude":116.4,"admin1":"北京","country":"中国"}]})"};
    };
protected:
    QNetworkReply *createRequest(Operation, const QNetworkRequest &request, QIODevice *) override {
        requests << request.url();
        return new FakeReply(request, respond(request.url()), this);
    }
};

class WeatherTest : public QObject {
    Q_OBJECT
private slots:
    void init() {
        m_directory = std::make_unique<QTemporaryDir>();
        QVERIFY(m_directory->isValid());
        qputenv("XDG_STATE_HOME", (m_directory->path() + QStringLiteral("/state")).toUtf8());
        qputenv("XDG_CONFIG_HOME", (m_directory->path() + QStringLiteral("/config")).toUtf8());
    }
    void parsingAndUnits() {
        const auto report = Weather::parseOpenMeteo(QJsonDocument::fromJson(meteo).object());
        QVERIFY(report);
        QCOMPARE(report->days.size(), 3);
        QCOMPARE(report->days.first().date, QDate(2026, 12, 9));
        QCOMPARE(Weather::temperature(report->temperature, false), QStringLiteral("12°C"));
        QCOMPARE(Weather::temperature(0, true), QStringLiteral("32°F"));
        QCOMPARE(Weather::temperature(Weather::missing, false), QStringLiteral("—"));
        QVERIFY(!Weather::parseOpenMeteo({}));
        QVERIFY(!Weather::parseWttr({}));
        auto malformed = QJsonDocument::fromJson(meteo).object();
        auto current = malformed.value(QStringLiteral("current")).toObject();
        current.insert(QStringLiteral("temperature_2m"), QJsonValue::Null);
        malformed.insert(QStringLiteral("current"), current);
        QVERIFY(!Weather::parseOpenMeteo(malformed));
    }
    void fallbackDayAndNight() {
        const auto report = Weather::parseWttr(QJsonDocument::fromJson(wttr).object());
        QVERIFY(report);
        QCOMPARE(report->icon, Weather::iconForCode(0, true));
        QCOMPARE(report->days.size(), 1);
        QCOMPARE(report->days.first().icon, Weather::iconForCode(63));
        QVERIFY(Weather::iconForCode(0, false) != Weather::iconForCode(0, true));
    }
    void locationTimeZone() {
        auto json = QJsonDocument::fromJson(meteo).object();
        auto current = json.value(QStringLiteral("current")).toObject();
        current.insert(QStringLiteral("time"), QStringLiteral("2026-12-09T00:01"));
        json.insert(QStringLiteral("current"), current);
        const auto report = Weather::parseOpenMeteo(json);
        QVERIFY(report);
        QCOMPARE(report->days.size(), 2);
        QCOMPARE(report->days.first().date, QDate(2026, 12, 10));
    }
    void autoLocationAndBar() {
        FakeNetwork network;
        WeatherBackend backend(nullptr, &network);
        QTRY_VERIFY_WITH_TIMEOUT(backend.hasWeather() && !backend.loading(), 1000);
        QCOMPARE(backend.location(), QStringLiteral("上海"));
        QCOMPARE(backend.forecastDays().size(), 3);
        QVERIFY(backend.autoLocation());
        const auto line = QJsonDocument::fromJson(backend.currentBarLine()).object();
        QCOMPARE(line.value(QStringLiteral("text")).toString(), backend.icon());
        QCOMPARE(line.value(QStringLiteral("alt")).toString(), QStringLiteral("12°C"));
        QVERIFY(line.value(QStringLiteral("tooltip")).toString().contains(QStringLiteral("12°C")));
        QCOMPARE(network.requests.size(), 2);
    }
    void failurePreservesLastReport() {
        FakeNetwork network;
        WeatherBackend backend(nullptr, &network);
        QTRY_VERIFY_WITH_TIMEOUT(backend.hasWeather() && !backend.loading(), 1000);
        const QString lastTemperature = backend.temperature();
        network.respond = [](const QUrl &) -> Fixture { return {{}, QNetworkReply::HostNotFoundError}; };
        backend.refresh();
        QTRY_VERIFY_WITH_TIMEOUT(!backend.loading(), 1000);
        QVERIFY(backend.hasWeather());
        QCOMPARE(backend.temperature(), lastTemperature);
        QVERIFY(!backend.error().isEmpty());
        QVERIFY(backend.status().contains(QStringLiteral("上次")));
    }
    void openMeteoFallsBackToWttr() {
        FakeNetwork network;
        const auto normal = network.respond;
        network.respond = [normal](const QUrl &url) -> Fixture {
            if (url.host() == QStringLiteral("api.open-meteo.com")) return {{}, QNetworkReply::TimeoutError};
            return normal(url);
        };
        WeatherBackend backend(nullptr, &network);
        QTRY_VERIFY_WITH_TIMEOUT(backend.hasWeather() && !backend.loading(), 1000);
        QCOMPARE(backend.temperature(), QStringLiteral("9°C"));
        QVERIFY(backend.status().contains(QStringLiteral("wttr.in")));
        QVERIFY(backend.error().isEmpty());
    }
    void searchSelectionAndPersistence() {
        FakeNetwork network;
        WeatherBackend backend(nullptr, &network);
        QTRY_VERIFY_WITH_TIMEOUT(backend.hasWeather(), 1000);
        backend.search(QStringLiteral("北京"));
        QTRY_COMPARE_WITH_TIMEOUT(backend.suggestions().size(), 1, 1500);
        backend.selectSuggestion(0);
        QTRY_VERIFY_WITH_TIMEOUT(!backend.loading(), 1000);
        QCOMPARE(backend.location(), QStringLiteral("北京"));
        QVERIFY(!backend.autoLocation());
        QFile state(m_directory->path() + QStringLiteral("/state/omarchy/settings/weather.json"));
        QVERIFY(state.open(QIODevice::ReadOnly));
        QCOMPARE(QJsonDocument::fromJson(state.readAll()).object().value(QStringLiteral("name")).toString(), QStringLiteral("北京"));
        backend.toggleUnit();
        QCOMPARE(backend.temperature(), QStringLiteral("54°F"));
        QCOMPARE(QJsonDocument::fromJson(backend.currentBarLine()).object().value(QStringLiteral("alt")).toString(), QStringLiteral("54°F"));
        FakeNetwork restoredNetwork;
        WeatherBackend restored(nullptr, &restoredNetwork);
        QTRY_VERIFY_WITH_TIMEOUT(restored.hasWeather(), 1000);
        QCOMPARE(restored.location(), QStringLiteral("北京"));
        QVERIFY(restored.imperial());
        backend.useAutoLocation();
        QTRY_VERIFY_WITH_TIMEOUT(!backend.loading(), 1000);
        QVERIFY(backend.autoLocation());
        QCOMPARE(backend.location(), QStringLiteral("上海"));
    }
    void oldLocationResponseIsIgnored() {
        FakeNetwork network;
        const auto normal = network.respond;
        network.respond = [normal](const QUrl &url) -> Fixture {
            auto fixture = normal(url);
            if (url.host() == QStringLiteral("api.open-meteo.com")) fixture.delay = 250;
            return fixture;
        };
        WeatherBackend backend(nullptr, &network);
        QTRY_VERIFY_WITH_TIMEOUT(network.requests.size() >= 2, 1000);
        backend.setNamedLocation(QStringLiteral("新城市"));
        QTRY_VERIFY_WITH_TIMEOUT(backend.hasWeather() && !backend.loading(), 1500);
        QCOMPARE(backend.location(), QStringLiteral("新城市"));
        QTest::qWait(300);
        QCOMPARE(backend.location(), QStringLiteral("新城市"));
    }
    void cancelledSearchIsIgnored() {
        FakeNetwork network;
        const auto normal = network.respond;
        network.respond = [normal](const QUrl &url) -> Fixture {
            auto fixture = normal(url);
            if (url.host() == QStringLiteral("geocoding-api.open-meteo.com")) fixture.delay = 250;
            return fixture;
        };
        WeatherBackend backend(nullptr, &network);
        backend.search(QStringLiteral("北京"));
        QTest::qWait(350);
        backend.cancelSearch();
        QTest::qWait(350);
        QVERIFY(backend.suggestions().isEmpty());
        QVERIFY(!backend.searching());
    }
private:
    std::unique_ptr<QTemporaryDir> m_directory;
};

QTEST_GUILESS_MAIN(WeatherTest)
#include "weather_test.moc"
