QT = core
CONFIG += console c++20
CONFIG -= app_bundle
TARGET = chinese-calendar-test
INCLUDEPATH += $$PWD/../../../src
SOURCES += $$PWD/chinese_calendar_test.cpp
include(../clock.pri)
