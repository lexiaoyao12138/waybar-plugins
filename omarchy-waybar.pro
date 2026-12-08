QT += core gui qml quick quickcontrols2 network dbus
CONFIG += c++20

TARGET = omarchy-waybar
DESTDIR = build
OBJECTS_DIR = build/obj
MOC_DIR = build/moc

DEFINES += OMARCHY_WAYBAR_SOURCE_DIR=\\\"$$PWD\\\"

INCLUDEPATH += src /usr/include/LayerShellQt
LIBS += -lLayerShellQtInterface

SOURCES += \
    src/main.cpp \
    src/shell_bridge.cpp \
    src/chinese_calendar.cpp \
    src/audio_backend.cpp \
    src/network_backend.cpp \
    src/weather_backend.cpp \
    src/weather_model.cpp \
    src/daemon_server.cpp

HEADERS += \
    src/ipc_common.h \
    src/shell_bridge.h \
    src/chinese_calendar.h \
    src/audio_backend.h \
    src/network_backend.h \
    src/weather_backend.h \
    src/weather_model.h \
    src/daemon_server.h

# Vendored C++ astronomical calendar; no runtime network dependencies.
SOURCES += $$files(src/third_party/sxtwl/*.cpp)
HEADERS += $$files(src/third_party/sxtwl/*.h)
