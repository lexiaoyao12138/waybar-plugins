#include "quota_popup.h"
#include "shell_bridge.h"
#include "codex_backend.h"
#include "antigravity_backend.h"
#include <QFile>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QtTest>

class QuotaPopupTest : public QObject {
    Q_OBJECT
private slots:
    void hoverLifecycle() {
        ShellBridge bridge;
        CodexBackend codex(nullptr, "/nonexistent/codex");
        AntigravityBackend antigravity(nullptr, "/nonexistent/agy");
        QuotaPopup popup(&bridge, &codex, &antigravity);
        QQuickWindow window;
        popup.setWindow(&window);

        popup.enter("unknown");
        QTest::qWait(260);
        QVERIFY(!window.isVisible());
        popup.enter("codex");
        popup.leave("codex");
        QTest::qWait(260);
        QVERIFY(!window.isVisible());

        popup.enter("codex");
        QTRY_VERIFY(window.isVisible());
        QCOMPARE(popup.title(), QStringLiteral("OpenAI · Codex"));
        popup.enter("antigravity-gemini");
        popup.leave("codex");
        QTest::qWait(260);
        QVERIFY(window.isVisible());
        QCOMPARE(popup.title(), QStringLiteral("Antigravity · Gemini"));
        popup.leave("antigravity-gemini");
        popup.setHovered(true);
        QTest::qWait(260);
        QVERIFY(window.isVisible());
        popup.setHovered(false);
        QTRY_VERIFY(!window.isVisible());

        popup.enter("codex");
        QTRY_VERIFY(window.isVisible());
        bridge.openPanel("clock");
        QVERIFY(!window.isVisible());
        popup.enter("codex");
        QTest::qWait(260);
        QVERIFY(!window.isVisible());
        bridge.closePanel();
        popup.enter("antigravity-claude");
        QTRY_VERIFY(window.isVisible());
        QCOMPARE(popup.title(), QStringLiteral("Antigravity · Claude / GPT"));
        popup.close();
    }

    void qmlAndPlainText() {
        QTemporaryDir fixture;
        QFile agy(fixture.filePath("agy"));
        QVERIFY(agy.open(QIODevice::WriteOnly));
        agy.write("#!/bin/sh\nprintf '%s\\n' '{\"status\":\"ERROR\"}'\n");
        agy.close();
        QVERIFY(agy.setPermissions(QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner));
        QFile codexScript(fixture.filePath("codex"));
        QVERIFY(codexScript.open(QIODevice::WriteOnly));
        codexScript.write(R"PY(#!/usr/bin/python3
import json,sys
for line in sys.stdin:
    request=json.loads(line)
    if request['method']=='initialize':
        print(json.dumps({'id':1,'result':{}}),flush=True)
    elif request['method']=='account/rateLimits/read':
        print(json.dumps({'id':2,'result':{'rateLimits':{'planType':'plus <&>',
            'primary':{'usedPercent':20,'windowDurationMins':300,'resetsAt':1797300000},
            'secondary':{'usedPercent':35,'windowDurationMins':10080,'resetsAt':1797400000}}}}),flush=True)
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
        popup.enter("codex");
        QTRY_VERIFY(window->isVisible());
        QTRY_VERIFY(popup.details().contains("plus <&>"));
        QVERIFY(!popup.details().contains("&lt;"));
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
        popup.close();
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
