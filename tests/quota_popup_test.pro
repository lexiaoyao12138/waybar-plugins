QT += core gui qml quick quickcontrols2 network dbus testlib
CONFIG += console c++20 testcase
CONFIG -= app_bundle
TARGET = quota-popup-test
INCLUDEPATH += $$PWD/../src /usr/include/LayerShellQt
LIBS += -lLayerShellQtInterface
DEFINES += TEST_SOURCE_DIR=\\\"$$PWD/..\\\"
SOURCES += $$PWD/quota_popup_test.cpp $$PWD/../src/quota_popup.cpp $$PWD/../src/shell_bridge.cpp
HEADERS += $$PWD/../src/quota_popup.h $$PWD/../src/shell_bridge.h
include(../plugins/clock/clock.pri)
include(../plugins/codex/codex.pri)
include(../plugins/antigravity/antigravity.pri)
