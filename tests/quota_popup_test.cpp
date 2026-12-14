#include "quota_popup.h"
#include "shell_bridge.h"
#include "codex_backend.h"
#include "antigravity_backend.h"
#include <QFile>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QtTest>

static QQuickItem *findItem(QQuickItem *parent, const QString &name) {
    if (parent->objectName() == name) return parent;
    for (auto *child : parent->childItems())
        if (auto *item = findItem(child, name)) return item;
    return nullptr;
}

class QuotaPopupTest : public QObject {
    Q_OBJECT
private slots:
    void rapidSwitchAndReopen() {
        ShellBridge bridge;
        CodexBackend codex(nullptr, "/nonexistent/codex");
        AntigravityBackend antigravity(nullptr, "/nonexistent/agy");
        QuotaPopup popup(&bridge, &codex, &antigravity);
        for (int i = 0; i < 40; ++i) {
            popup.toggle("codex");
            QCOMPARE(bridge.activePanel(), QStringLiteral("codex"));
            popup.toggle("antigravity-gemini");
            QCOMPARE(bridge.activePanel(), QStringLiteral("antigravity-gemini"));
            bridge.openPanel("clock");
            QVERIFY(!popup.opened());
        }
        popup.toggle("codex");
        bridge.openPanel("weather");
        QTest::qWait(350);
        popup.close(); // Closing an inactive quota card never closes another panel.
        QCOMPARE(bridge.activePanel(), QStringLiteral("weather"));
        popup.toggle("codex");
        popup.toggle("codex"); // Start closing, then reverse it immediately.
        popup.toggle("antigravity-gemini");
        QTest::qWait(350);
        QVERIFY(popup.opened());
        QCOMPARE(bridge.activePanel(), QStringLiteral("antigravity-gemini"));
        popup.close();
        QSignalSpy ticks(&popup, &QuotaPopup::countdownChanged);
        QTest::qWait(1100);
        QCOMPARE(ticks.count(), 0);
    }

    void clickLifecycle() {
        ShellBridge bridge;
        CodexBackend codex(nullptr, "/nonexistent/codex");
        AntigravityBackend antigravity(nullptr, "/nonexistent/agy");
        QuotaPopup popup(&bridge, &codex, &antigravity);

        popup.toggle("unknown");
        QVERIFY(!popup.opened());
        popup.toggle("codex");
        QVERIFY(popup.opened());
        QCOMPARE(popup.title(), QStringLiteral("OpenAI · Codex"));
        QTest::qWait(300);
        QVERIFY(popup.opened());
        popup.toggle("unknown");
        QVERIFY(popup.opened());
        QCOMPARE(popup.title(), QStringLiteral("OpenAI · Codex"));
        popup.toggle("antigravity-gemini");
        QVERIFY(popup.opened());
        QCOMPARE(popup.title(), QStringLiteral("Antigravity · Gemini"));
        popup.toggle("antigravity-gemini");
        QVERIFY(!popup.opened());
        popup.toggle("codex");
        QVERIFY(popup.opened());
        bridge.openPanel("clock");
        QVERIFY(!popup.opened());
        popup.toggle("antigravity-claude");
        QVERIFY(popup.opened());
        QCOMPARE(bridge.activePanel(), QStringLiteral("antigravity-claude"));
        QCOMPARE(popup.title(), QStringLiteral("Antigravity · Claude / GPT"));
        popup.close();
        QVERIFY(!popup.opened());
        popup.toggle("antigravity-claude");
        QVERIFY(popup.opened());
        QTest::qWait(1600); // Opening no longer starts an automatic dismissal.
        QVERIFY(popup.opened());
        popup.toggle("codex");
        QTest::qWait(350);
        QVERIFY(popup.opened());
        popup.close();
    }

    void resetCountdown() {
        const qint64 now = 1800000000;
        QCOMPARE(QuotaPopup::countdown(now + 5 * 3600, 300, now), QStringLiteral("05h 00m"));
        QCOMPARE(QuotaPopup::countdown(now + 3600 + 30 * 60, 300, now), QStringLiteral("01h 30m"));
        QCOMPARE(QuotaPopup::countdown(now + 60, 300, now + 1), QStringLiteral("00h 01m"));
        QCOMPARE(QuotaPopup::countdown(now + 60, 300, now + 60), QStringLiteral("00h 00m"));
        QCOMPARE(QuotaPopup::countdown(now - 1, 300, now), QStringLiteral("00h 00m"));
        QCOMPARE(QuotaPopup::countdown(now + 7 * 86400, 10080, now), QStringLiteral("07d 00h"));
        QCOMPARE(QuotaPopup::countdown(now + 2 * 86400 + 3 * 3600, 10080, now), QStringLiteral("02d 03h"));
        QCOMPARE(QuotaPopup::countdown(now + 86400, 10080, now + 3600), QStringLiteral("00d 23h"));
        QCOMPARE(QuotaPopup::countdown(0, 10080, now), QStringLiteral("--d --h"));
        QCOMPARE(QuotaPopup::countdown(0, 300, now), QStringLiteral("--h --m"));
    }

    void qmlAndPlainText() {
        QTemporaryDir fixture;
        QFile agy(fixture.filePath("agy"));
        QVERIFY(agy.open(QIODevice::WriteOnly));
        agy.write(R"PY(#!/usr/bin/python3
import json
print(json.dumps({'status':'SUCCESS','command':{'name':'usage','data':{'groups':[{'buckets':[
    {'id':'gemini-5h','remaining_fraction':0,'reset_time':'1970-01-01T00:00:00Z'},
    {'id':'gemini-weekly','remaining_fraction':1,'reset_time':'1970-01-01T00:00:00Z'}]}]}}}))
)PY");
        agy.close();
        QVERIFY(agy.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        QFile codexScript(fixture.filePath("codex"));
        QVERIFY(codexScript.open(QIODevice::WriteOnly));
        codexScript.write(R"PY(#!/usr/bin/python3
import json,sys,time
for line in sys.stdin:
    request=json.loads(line)
    if request['method']=='initialize':
        print(json.dumps({'id':1,'result':{}}),flush=True)
    elif request['method']=='account/rateLimits/read':
        print(json.dumps({'id':2,'result':{'rateLimits':{'planType':'plus <&>',
            'primary':{'usedPercent':20,'windowDurationMins':300,'resetsAt':int(time.time())+4*3600+30*60},
            'secondary':{'usedPercent':35,'windowDurationMins':10080,'resetsAt':int(time.time())+2*86400+3*3600}}}}),flush=True)
)PY");
        codexScript.close();
        QVERIFY(codexScript.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        ShellBridge bridge;
        CodexBackend codex(nullptr, codexScript.fileName());
        AntigravityBackend antigravity(nullptr, agy.fileName());
        QuotaPopup popup(&bridge, &codex, &antigravity);
        QQmlApplicationEngine engine;
        engine.addImportPath(QStringLiteral(TEST_SOURCE_DIR "/qml"));
        engine.rootContext()->setContextProperty("ShellBridge", &bridge);
        engine.rootContext()->setContextProperty("QuotaPopupController", &popup);
        QSignalSpy warnings(&engine, &QQmlEngine::warnings);
        engine.loadData(R"QML(
import QtQuick
import QtQuick.Window
Window {
    width: 800; height: 700; visible: true; color: "transparent"
    readonly property rect inputRect: Qt.rect(quota.inputRect.x, quota.inputRect.y + 60,
        quota.inputRect.width, quota.inputRect.height)
    QuotaPopup { id: quota; anchors.fill: parent; anchors.topMargin: 60 }
})QML", QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/qml/QuotaTest.qml")));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(window);
        auto *panel = window->findChild<QObject *>("quotaPanel");
        QVERIFY(panel);
        QCOMPARE(panel->property("shown").toDouble(), 0.0);
        popup.toggle("codex");
        QVERIFY(panel->property("shown").toDouble() < 1.0);
        QTRY_VERIFY(window->isVisible());
        QTRY_COMPARE(popup.windows().size(), 2);
        QCOMPARE(popup.windows()[0].toMap().value("remaining").toDouble(), 80.0);
        QCOMPARE(popup.windows()[1].toMap().value("remaining").toDouble(), 65.0);
        QCOMPARE(popup.windows()[0].toMap().value("countdown").toString(), QStringLiteral("04h 30m"));
        QCOMPARE(popup.windows()[1].toMap().value("countdown").toString(), QStringLiteral("02d 03h"));
        QCOMPARE(popup.windows()[0].toMap().value("group").toString(), QStringLiteral("codex · plus <&>"));
        QVERIFY(!popup.details().contains("剩余"));
        QTRY_VERIFY(findItem(window->contentItem(), "quotaProgress0"));
        auto *progress = findItem(window->contentItem(), "quotaProgress0");
        auto *countdown = findItem(window->contentItem(), "quotaCountdown0");
        QVERIFY(countdown);
        QCOMPARE(progress->property("remaining").toDouble(), 80.0);
        QCOMPARE(countdown->property("text").toString(), QStringLiteral("重置 04h 30m"));
        QPointer<QQuickItem> originalProgress(progress);
        QSignalSpy contentChanges(&popup, &QuotaPopup::contentChanged);
        QSignalSpy ticks(&popup, &QuotaPopup::countdownChanged);
        QTRY_VERIFY_WITH_TIMEOUT(ticks.count() > 0, 1500);
        QCOMPARE(panel->property("shown").toDouble(), 1.0);
        QCOMPARE(contentChanges.count(), 0);
        QCOMPARE(findItem(window->contentItem(), "quotaProgress0"), originalProgress.data());
        QVERIFY(window->width() > 0 && window->height() > 0);
        auto *text = window->findChild<QObject *>("quotaDetails");
        QVERIFY(text);
        QCOMPARE(text->property("text").toString(), popup.details());
        QTest::qWait(150);
        const auto picture = window->grabWindow();
        QVERIFY(!picture.isNull());
        QVERIFY(picture.pixelColor(0, 0).alpha() == 0);
        const QRect card = window->property("inputRect").toRect();
        const qreal scale = qreal(picture.width()) / window->width();
        const auto alphaAt = [&](qreal x, qreal y) {
            return picture.pixelColor(qRound(x * scale), qRound(y * scale)).alpha();
        };
        QVERIFY(alphaAt(card.left() - 8, card.center().y()) > 0);
        QVERIFY(alphaAt(card.center().x(), card.bottom() + 16) > 0);
        QVERIFY(alphaAt(card.center().x(), card.bottom() + 16)
                > alphaAt(card.center().x(), card.top() - 16));
        QVERIFY(alphaAt(card.center().x(), card.center().y()) > 200);
        const auto imagePath = qEnvironmentVariable("QUOTA_POPUP_PREVIEW");
        if (!imagePath.isEmpty()) {
            QVERIFY(picture.save(imagePath));
            window->setColor(QColor("#697080"));
            QTest::qWait(60);
            QVERIFY(window->grabWindow().save(imagePath + ".background.png"));
        }
        QCOMPARE(warnings.count(), 0);
        auto *closeButton = window->findChild<QObject *>("quotaCloseButton");
        QVERIFY(closeButton);
        QVERIFY(QMetaObject::invokeMethod(closeButton, "clicked"));
        QVERIFY(!popup.opened());
        QVERIFY(panel->property("shown").toDouble() > 0.0);
        QTRY_COMPARE(panel->property("shown").toDouble(), 0.0);
        popup.toggle("antigravity-gemini");
        QTRY_COMPARE(popup.windows().size(), 2);
        QCOMPARE(popup.windows()[0].toMap().value("remaining").toDouble(), 0.0);
        QCOMPARE(popup.windows()[1].toMap().value("remaining").toDouble(), 100.0);
        QCOMPARE(popup.windows()[0].toMap().value("countdown").toString(), QStringLiteral("--h --m"));
        QCOMPARE(popup.windows()[1].toMap().value("countdown").toString(), QStringLiteral("--d --h"));
        QTest::qWait(150);
        if (!imagePath.isEmpty()) QVERIFY(window->grabWindow().save(imagePath + ".antigravity.png"));
        QCOMPARE(warnings.count(), 0);
        // Pointer movement never closes a click-opened panel.
        QTest::mouseMove(window, card.center());
        QTest::mouseMove(window, QPoint(10, 650));
        QTest::qWait(1600);
        QVERIFY(popup.opened());
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, card.center());
        QVERIFY(popup.opened());
        QTest::keyClick(window, Qt::Key_Escape);
        QVERIFY(!popup.opened());
        popup.toggle("codex");
        QTRY_COMPARE(panel->property("shown").toDouble(), 1.0);
        QTest::mouseClick(window, Qt::LeftButton, Qt::NoModifier, QPoint(10, 650));
        QVERIFY(!popup.opened());
        popup.toggle("antigravity-gemini");
        QTRY_COMPARE(panel->property("shown").toDouble(), 1.0);
        QTest::keyClick(window, Qt::Key_Tab);
        QCOMPARE(bridge.activePanel(), QStringLiteral("clock"));
        QVERIFY(!popup.opened());
        QCOMPARE(warnings.count(), 0);
    }

    void sharedPanelShadow() {
        ShellBridge bridge;
        QQmlApplicationEngine engine;
        engine.addImportPath(QStringLiteral(TEST_SOURCE_DIR "/qml"));
        engine.rootContext()->setContextProperty("ShellBridge", &bridge);
        QSignalSpy warnings(&engine, &QQmlEngine::warnings);
        engine.loadData(R"QML(
import QtQuick
import QtQuick.Window
import qs.Ui
Window {
    width: 640; height: 600; visible: true; color: "transparent"
    KeyboardPanel {
        open: true; centerOnBar: true; contentWidth: 300; contentHeight: 180
        gap: 60
        content: Item {}
    }
})QML");
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(window);
        QTest::qWait(300);
        const auto picture = window->grabWindow();
        QVERIFY(!picture.isNull());
        const qreal scale = qreal(picture.width()) / window->width();
        QVERIFY(picture.pixelColor(qRound(160 * scale), qRound(150 * scale)).alpha() > 0);
        QVERIFY(picture.pixelColor(qRound(320 * scale), qRound(256 * scale)).alpha() > 0);
        QVERIFY(picture.pixelColor(0, 0).alpha() == 0);
        QCOMPARE(warnings.count(), 0);
    }
};

int main(int argc, char **argv) {
    QGuiApplication app(argc, argv);
    app.setQuitOnLastWindowClosed(false);
    QQuickStyle::setStyle("Basic");
    QStandardPaths::setTestModeEnabled(true);
    QuotaPopupTest test;
    return QTest::qExec(&test, argc, argv);
}

#include "quota_popup_test.moc"
