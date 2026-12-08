QT = core
CONFIG += console c++20
CONFIG -= app_bundle
TARGET = chinese-calendar-test
INCLUDEPATH += ../src
SOURCES += chinese_calendar_test.cpp ../src/chinese_calendar.cpp
SOURCES += $$files(../src/third_party/sxtwl/*.cpp)
