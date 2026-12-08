QT = core testlib
CONFIG += console c++20 testcase
CONFIG -= app_bundle
TARGET = codex-test
INCLUDEPATH += $$PWD/../../../src
SOURCES += $$PWD/codex_test.cpp
include(../codex.pri)
