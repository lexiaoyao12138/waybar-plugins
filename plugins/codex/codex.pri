include(../../src/quota_gauge.pri)
QT += network
INCLUDEPATH += $$PWD/src
SOURCES += $$PWD/src/codex_backend.cpp $$PWD/src/codex_quota.cpp $$PWD/src/codex_image.cpp
HEADERS += $$PWD/src/codex_backend.h $$PWD/src/codex_quota.h $$PWD/src/codex_image.h
