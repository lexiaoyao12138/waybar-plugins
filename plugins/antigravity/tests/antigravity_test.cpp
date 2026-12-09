#include "antigravity_backend.h"
#include "quota_gauge.h"
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QTemporaryDir>
#include <QTest>

static const QByteArray report = R"JSON({"status":"SUCCESS","command":{"name":"usage","data":{"groups":[
 {"name":"Localized title","buckets":[
  {"id":"gemini-weekly","remaining_fraction":0.995955,"reset_time":"2026-12-14T06:10:56Z"},
  {"id":"gemini-5h","remaining_fraction":0.993811,"window":"5h"}]},
 {"name":"Third-party models","buckets":[
  {"id":"3p-5h","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"},
  {"id":"3p-weekly","remaining_fraction":0,"reset_time":"2026-12-14T06:10:56Z"}]}]}}})JSON";
static QJsonObject object(const QByteArray &bytes) { return QJsonDocument::fromJson(bytes).object(); }
static bool writeFile(const QString &path, const QByteArray &data) {
    QFile file(path);
    return file.open(QIODevice::WriteOnly) && file.write(data) == data.size();
}

class AntigravityTest : public QObject {
    Q_OBJECT
private slots:
    void measuredGroupsAndResets() {
        const auto quotas = Antigravity::parseReport(object(report));
        QVERIFY(quotas.has_value());
        QCOMPARE(quotas->size(), 2);
        const auto gemini = quotas->value("gemini");
        QVERIFY(qAbs(gemini.fiveHourRemaining - 99.3811) < 0.0001);
        QVERIFY(qAbs(gemini.weeklyRemaining - 99.5955) < 0.0001);
        QCOMPARE(quotas->value("claude").fiveHourRemaining, 100.0);
        QCOMPARE(quotas->value("claude").weeklyRemaining, 0.0);
        QVERIFY(gemini.tooltip.contains(QStringLiteral("重置")));
        QCOMPARE(gemini.windows.size(), 2);
        QCOMPARE(gemini.windows[0].toObject().value("minutes").toInt(), 300);
        QCOMPARE(gemini.windows[1].toObject().value("minutes").toInt(), 10080);
        QCOMPARE(gemini.windows[1].toObject().value("resetsAt").toInteger(),
            QDateTime::fromString("2026-12-14T06:10:56Z", Qt::ISODate).toSecsSinceEpoch());
        QCOMPARE(quotas->value("claude").windows[0].toObject().value("resetsAt").toInteger(), qint64(0));
        QVERIFY(!quotas->value("claude").tooltip.contains("1970"));
        QVERIFY(gemini.tooltip.indexOf(QStringLiteral("5 小时")) < gemini.tooltip.indexOf(QStringLiteral("7 天")));
    }
    void unknownAndDisabledBuckets() {
        const auto quotas = Antigravity::parseReport(object(R"({"status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"buckets":[
          {"id":"gemini-5h","remaining_fraction":null},
          {"id":"gemini-weekly","remaining_fraction":1,"disabled":true},
          {"id":"3p-5h","remaining_fraction":2},
          {"id":"3p-weekly","remaining_fraction":-0.1},
          {"id":"other-5h","remaining_fraction":1}
        ]}]}}})"));
        QVERIFY(quotas.has_value());
        QVERIFY(!quotas->value("gemini").available());
        QVERIFY(!quotas->value("claude").available());
        QCOMPARE(quotas->value("gemini").fiveHourRemaining, -1.0);
        QVERIFY(!Antigravity::parseReport(object(R"({"status":"ERROR"})")));
        QVERIFY(!Antigravity::parseReport(object(R"({"status":"SUCCESS","command":{"name":"usage","data":{}}})")));
    }
    void sharedGauge() {
        const auto google = QuotaGauge::svg(80, false, QString(QChar(0xf1a0)));
        const auto openai = QuotaGauge::svg(80, false, QString(QChar(0xec81)));
        QString expected = openai;
        expected.replace(QChar(0xec81), QChar(0xf1a0));
        QCOMPARE(google, expected);
    }
    void processRefreshAndFailure() {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        QVERIFY(writeFile(dir.filePath("report"), report));
        const QByteArray script = R"PY(#!/usr/bin/python3
import json,os,pathlib,sys
root=pathlib.Path(__file__).parent
assert sys.argv[1:] == ['usage','--json']
assert os.environ['AGY_CLI_DISABLE_AUTO_UPDATE'] == 'true'
assert pathlib.Path(os.environ['BROWSER']).is_file()
assert pathlib.Path.cwd() != root
if (root/'fail').exists():
    print('SECRET_DO_NOT_DISPLAY',file=sys.stderr)
    sys.exit(1)
data=(root/'report').read_text()
sys.stdout.write(data[:20]);sys.stdout.flush()
sys.stdout.write(data[20:]);sys.stdout.flush()
)PY";
        const QString executable = dir.filePath("agy");
        QVERIFY(writeFile(executable, script));
        QVERIFY(QFile::setPermissions(executable, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        AntigravityBackend backend(nullptr, executable);
        QTRY_VERIFY(object(backend.currentBarLine("gemini")).value("fiveHourRemaining").toDouble(-1) > 99);
        QCOMPARE(object(backend.currentBarLine("claude")).value("weeklyRemaining").toDouble(), 0.0);
        const double last = object(backend.currentBarLine("gemini")).value("fiveHourRemaining").toDouble();
        QVERIFY(writeFile(dir.filePath("fail"), ""));
        backend.refresh();
        QTRY_VERIFY(object(backend.currentBarLine("gemini")).value("class").toArray().contains(QStringLiteral("stale")));
        QCOMPARE(object(backend.currentBarLine("gemini")).value("fiveHourRemaining").toDouble(), last);
        QVERIFY(!backend.currentBarLine("gemini").contains("SECRET_DO_NOT_DISPLAY"));
    }
    void missingExecutable() {
        AntigravityBackend backend(nullptr, QStringLiteral("/nonexistent/omarchy-agy-test"));
        QTRY_VERIFY(object(backend.currentBarLine("gemini")).value("tooltip").toString().contains(QStringLiteral("无法启动")));
        QCOMPARE(object(backend.currentBarLine("gemini")).value("fiveHourRemaining").toDouble(), -1.0);
    }
};
QTEST_GUILESS_MAIN(AntigravityTest)
#include "antigravity_test.moc"
