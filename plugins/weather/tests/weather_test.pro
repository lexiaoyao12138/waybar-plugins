QT = core network testlib
CONFIG += console c++20 testcase
CONFIG -= app_bundle
TARGET = weather-test
INCLUDEPATH += $$PWD/../../../src
SOURCES += $$PWD/weather_test.cpp
include(../weather.pri)
