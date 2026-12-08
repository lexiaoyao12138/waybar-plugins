QT = core testlib
CONFIG += console c++20 testcase
CONFIG -= app_bundle
TARGET = antigravity-test
SOURCES += $$PWD/antigravity_test.cpp
include(../antigravity.pri)
