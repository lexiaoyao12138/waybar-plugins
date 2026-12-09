#include "quota_popup.h"
#include "shell_bridge.h"
#include "codex_backend.h"
#include "antigravity_backend.h"
#include <QFile>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickItem>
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
    void clickLifecycle() {
        ShellBridge bridge;
        CodexBackend codex(nullptr, "/nonexistent/codex");
        AntigravityBackend antigravity(nullptr, "/nonexistent/agy");
        QuotaPopup popup(&bridge, &codex, &antigravity);
        popup.toggle("codex"); // Safe before the QML window is attached.
        QQuickWindow window;
        popup.setWindow(&window);

        popup.toggle("unknown");
        QVERIFY(!window.isVisible());
        popup.toggle("codex");
        QVERIFY(window.isVisible());
        QCOMPARE(popup.title(), QStringLiteral("OpenAI · Codex"));
        QTest::qWait(300);
        QVERIFY(window.isVisible()); // Time to move from the icon to the panel.
        popup.toggle("unknown");
        QVERIFY(window.isVisible());
        QCOMPARE(popup.title(), QStringLiteral("OpenAI · Codex"));
        popup.toggle("antigravity-gemini");
        QVERIFY(window.isVisible());
        QCOMPARE(popup.title(), QStringLiteral("Antigravity · Gemini"));
        popup.toggle("antigravity-gemini");
        QVERIFY(!window.isVisible());
        popup.toggle("codex");
        QVERIFY(window.isVisible());
        bridge.openPanel("clock");
        QVERIFY(!window.isVisible());
        popup.toggle("antigravity-claude");
        QVERIFY(window.isVisible());
        QVERIFY(bridge.activePanel().isEmpty());
        QCOMPARE(popup.title(), QStringLiteral("Antigravity · Claude / GPT"));
        popup.close();
        QVERIFY(!window.isVisible());
        popup.toggle("antigravity-claude");
        QVERIFY(window.isVisible());
        QTRY_VERIFY_WITH_TIMEOUT(!window.isVisible(), 1800);
        popup.toggle("codex");
        popup.setHovered(true);
        QTest::qWait(1400);
        QVERIFY(window.isVisible());
        popup.setHovered(false);
        QTest::qWait(100);
        popup.setHovered(true); // Re-entry cancels the pending dismissal.
        QTest::qWait(300);
        QVERIFY(window.isVisible());
        popup.setHovered(false);
        QTRY_VERIFY_WITH_TIMEOUT(!window.isVisible(), 700);
        popup.setHovered(true); // Hovering never opens a closed popup.
        QVERIFY(!window.isVisible());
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
        engine.load(QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/qml/QuotaPopup.qml")));
        QVERIFY(!engine.rootObjects().isEmpty());
        auto *window = qobject_cast<QQuickWindow *>(engine.rootObjects().first());
        QVERIFY(window);
        popup.setWindow(window);
        popup.toggle("codex");
        QTRY_VERIFY(window->isVisible());
        popup.setHovered(true);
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
        QSignalSpy ticks(&popup, &QuotaPopup::contentChanged);
        QTRY_VERIFY_WITH_TIMEOUT(ticks.count() > 0, 1500);
        QVERIFY(window->width() > 0 && window->height() > 0);
        auto *text = window->findChild<QObject *>("quotaDetails");
        QVERIFY(text);
        QCOMPARE(text->property("text").toString(), popup.details());
        QTest::qWait(150);
        const auto picture = window->grabWindow();
        QVERIFY(!picture.isNull());
        QVERIFY(picture.pixelColor(0, 0).alpha() == 0);
        QVERIFY(picture.pixelColor(picture.width() / 2, picture.height() / 2).alpha() > 200);
        const QRect card = window->property("inputRect").toRect();
        const qreal scale = qreal(picture.width()) / window->width();
        const auto alphaAt = [&](qreal x, qreal y) {
            return picture.pixelColor(qRound(x * scale), qRound(y * scale)).alpha();
        };
        QVERIFY(alphaAt(card.left() - 8, card.center().y()) > 0);
        QVERIFY(alphaAt(card.center().x(), card.bottom() + 16) > 0);
        QVERIFY(alphaAt(card.center().x(), card.bottom() + 16)
                > alphaAt(card.center().x(), card.top() - 16));
        QVERIFY(!window->mask().contains(QPoint(0, card.center().y())));
        QVERIFY(window->mask().contains(card.center()));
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
        QVERIFY(!window->isVisible());
        popup.toggle("antigravity-gemini");
        popup.setHovered(true);
        QTRY_COMPARE(popup.windows().size(), 2);
        QCOMPARE(popup.windows()[0].toMap().value("remaining").toDouble(), 0.0);
        QCOMPARE(popup.windows()[1].toMap().value("remaining").toDouble(), 100.0);
        QCOMPARE(popup.windows()[0].toMap().value("countdown").toString(), QStringLiteral("--h --m"));
        QCOMPARE(popup.windows()[1].toMap().value("countdown").toString(), QStringLiteral("--d --h"));
        QTest::qWait(150);
        if (!imagePath.isEmpty()) QVERIFY(window->grabWindow().save(imagePath + ".antigravity.png"));
        QCOMPARE(warnings.count(), 0);
        popup.setHovered(false);
        QTRY_VERIFY_WITH_TIMEOUT(!window->isVisible(), 700);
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
