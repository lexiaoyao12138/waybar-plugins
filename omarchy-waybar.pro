QT += core gui qml quick quickcontrols2 network dbus
CONFIG += c++20

TARGET = omarchy-waybar
DESTDIR = build
OBJECTS_DIR = build/obj
MOC_DIR = build/moc

DEFINES += OMARCHY_WAYBAR_SOURCE_DIR=\\\"$$PWD\\\"

INCLUDEPATH += src /usr/include/LayerShellQt
LIBS += -lLayerShellQtInterface

# Shared application host and IPC. Plugin sources are owned by each module.
SOURCES += \
    src/main.cpp \
    src/shell_bridge.cpp \
    src/quota_popup.cpp \
    src/daemon_server.cpp

HEADERS += \
    src/ipc_common.h \
    src/shell_bridge.h \
    src/quota_popup.h \
    src/daemon_server.h

include(plugins/clock/clock.pri)
include(plugins/audio/audio.pri)
include(plugins/network/network.pri)
include(plugins/weather/weather.pri)
include(plugins/codex/codex.pri)
include(plugins/antigravity/antigravity.pri)
