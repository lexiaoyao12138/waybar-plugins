#include "codex_backend.h"
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QTemporaryDir>
#include <QTest>

static QJsonObject parse(const QByteArray &json) { return QJsonDocument::fromJson(json).object(); }
static QJsonObject line(const CodexBackend &backend) { return parse(backend.currentBarLine()); }

class CodexTest : public QObject {
    Q_OBJECT
private slots:
    void windowsAndBuckets() {
        const auto quota = Codex::parseQuota(parse(R"({"rateLimitsByLimitId":{
          "codex":{"planType":"plus","primary":{"usedPercent":4,"windowDurationMins":300,"resetsAt":1796728087},"secondary":{"usedPercent":60,"windowDurationMins":10080}},
          "other":{"primary":{"usedPercent":95,"windowDurationMins":60}}
        }})"));
        QVERIFY(quota.available);
        QCOMPARE(quota.text, QStringLiteral("Codex 96% · 40%"));
        QCOMPARE(quota.fiveHourRemaining, 96.0);
        QCOMPARE(quota.weeklyRemaining, 40.0);
        QCOMPARE(quota.windows.size(), 3);
        QCOMPARE(quota.windows[0].toObject().value("resetsAt").toInteger(), qint64(1796728087));
        QCOMPARE(quota.windows[1].toObject().value("minutes").toInt(), 10080);
        QCOMPARE(quota.windows[1].toObject().value("resetsAt").toInteger(), qint64(0));
        QVERIFY(quota.tooltip.contains(QStringLiteral("5 小时")));
        QVERIFY(quota.tooltip.contains(QStringLiteral("7 天")));
        QVERIFY(quota.tooltip.contains(QStringLiteral("plus")));
        QVERIFY(quota.tooltip.contains(QStringLiteral("重置")));
        QVERIFY(quota.tooltip.contains(QStringLiteral("5%")));
        QVERIFY(quota.classes.isEmpty()); // Other buckets do not override the default bucket.
    }
    void unknownAndCredits() {
        const auto unknown = Codex::parseQuota(parse(R"({"rateLimits":{"primary":null,"secondary":{"usedPercent":null}}})"));
        QVERIFY(!unknown.available);
        QCOMPARE(unknown.text, QStringLiteral("Codex --"));
        QCOMPARE(unknown.fiveHourRemaining, -1.0);
        QCOMPARE(unknown.weeklyRemaining, -1.0);
        const auto credits = Codex::parseQuota(parse(R"({"rateLimits":{"credits":{"hasCredits":true,"balance":"12.5"}}})"));
        QVERIFY(credits.available);
        QVERIFY(credits.tooltip.contains(QStringLiteral("12.5")));
        QVERIFY(credits.notes.contains(QStringLiteral("12.5")));
        QCOMPARE(credits.text, QStringLiteral("Codex 积分"));
        const auto exhausted = Codex::parseQuota(parse(R"({"rateLimits":{"primary":{"usedPercent":100,"windowDurationMins":300}}})"));
        QCOMPARE(exhausted.text, QStringLiteral("Codex 0%"));
        QVERIFY(exhausted.classes.contains(QStringLiteral("critical")));
    }
    void gaugeWindowIdentityAndDirection() {
        // The provider may return windows in a different order or other lengths.
        const auto reversed = Codex::parseQuota(parse(R"({"rateLimits":{"primary":{"usedPercent":70,"windowDurationMins":10080},"secondary":{"usedPercent":10,"windowDurationMins":300}}})"));
        QCOMPARE(reversed.fiveHourRemaining, 90.0);
        QCOMPARE(reversed.weeklyRemaining, 30.0);
        const auto otherWindow = Codex::parseQuota(parse(R"({"rateLimits":{"primary":{"usedPercent":10,"windowDurationMins":60}}})"));
        QCOMPARE(otherWindow.fiveHourRemaining, -1.0);
        const QString half = Codex::gaugeSvg(50);
        QVERIFY(half.contains("stroke-dasharray='31.7301 63.4602'"));
        QVERIFY(half.contains("transform='rotate(-90 12 12)'"));
        QVERIFY(!half.contains("#8dbfb2"));
        const QString full = Codex::gaugeSvg(100);
        QVERIFY(full.contains("stroke='#a5b4df'"));
        QVERIFY(!full.contains("stroke-dasharray"));
        const QString empty = Codex::gaugeSvg(0);
        QVERIFY(!empty.contains("stroke='#a5b4df'"));
        QVERIFY(!empty.contains("stroke-dasharray"));
        QVERIFY(Codex::gaugeSvg(-1).contains("stroke-dasharray='0.5 3'"));
        QVERIFY(Codex::gaugeSvg(50, true).contains("opacity='0.45'"));
        const auto weeklyOnly = Codex::parseQuota(parse(R"({"rateLimits":{"secondary":{"usedPercent":10,"windowDurationMins":10080}}})"));
        QCOMPARE(Codex::gaugeSvg(weeklyOnly.fiveHourRemaining), Codex::gaugeSvg(-1));
        QCOMPARE(Codex::gaugeSvg(reversed.fiveHourRemaining), Codex::gaugeSvg(90));
    }
    void protocolAndFailurePreservesLastReport() {
        QTemporaryDir dir;
        QVERIFY(dir.isValid());
        QFile script(dir.filePath("codex"));
        QVERIFY(script.open(QIODevice::WriteOnly));
        script.write(R"PY(#!/usr/bin/python3
import json, sys, pathlib
root = pathlib.Path(__file__).parent
for line in sys.stdin:
    request = json.loads(line)
    with (root / 'requests').open('a') as log:
        log.write(request['method'] + '\n')
    if request['method'] == 'initialize':
        print(json.dumps({'id': 1, 'result': {}}), flush=True)
    elif request['method'] == 'account/rateLimits/read':
        if (root / 'fail').exists():
            response = {'id': 2, 'error': {'message': 'SECRET_DO_NOT_DISPLAY'}}
        else:
            response = {'id': 2, 'result': {'rateLimits': {'primary': {'usedPercent': 20, 'windowDurationMins': 300}}}}
        # Simulate a notification and a fragmented pipe response.
        print(json.dumps({'method': 'account/updated', 'params': {}}), flush=True)
        data = json.dumps(response)
        sys.stdout.write(data[:10]); sys.stdout.flush()
        sys.stdout.write(data[10:] + '\n'); sys.stdout.flush()
)PY");
        script.close();
        QVERIFY(script.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        CodexBackend backend(nullptr, script.fileName());
        QTRY_COMPARE(line(backend).value("text").toString(), QStringLiteral("Codex 80%"));
        QCOMPARE(line(backend).value("fiveHourRemaining").toDouble(), 80.0);
        QCOMPARE(line(backend).value("weeklyRemaining").toDouble(), -1.0);
        QFile requests(dir.filePath("requests"));
        QVERIFY(requests.open(QIODevice::ReadOnly));
        QCOMPARE(requests.readAll(), QByteArray("initialize\ninitialized\naccount/rateLimits/read\n"));
        QFile fail(dir.filePath("fail"));
        QVERIFY(fail.open(QIODevice::WriteOnly));
        fail.close();
        QTRY_VERIFY_WITH_TIMEOUT(([&]() {
            backend.refresh();
            return line(backend).value("class").toArray().contains(QStringLiteral("stale"));
        })(), 5000);
        QCOMPARE(line(backend).value("text").toString(), QStringLiteral("Codex 80%"));
        QVERIFY(!backend.currentBarLine().contains("SECRET_DO_NOT_DISPLAY"));
    }
    void missingExecutable() {
        CodexBackend backend(nullptr, QStringLiteral("/nonexistent/omarchy-codex-test"));
        QTRY_VERIFY(line(backend).value("tooltip").toString().contains(QStringLiteral("无法启动")));
        QCOMPARE(line(backend).value("text").toString(), QStringLiteral("Codex --"));
        QVERIFY(line(backend).value("class").toArray().contains(QStringLiteral("unavailable")));
    }
};
QTEST_GUILESS_MAIN(CodexTest)
#include "codex_test.moc"
