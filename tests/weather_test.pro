QT = core network testlib
CONFIG += console c++20 testcase
CONFIG -= app_bundle
TARGET = weather-test
INCLUDEPATH += ../src
SOURCES += weather_test.cpp ../src/weather_backend.cpp ../src/weather_model.cpp
HEADERS += ../src/weather_backend.h ../src/weather_model.h
