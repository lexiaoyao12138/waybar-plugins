INCLUDEPATH += $$PWD/src
SOURCES += $$PWD/src/chinese_calendar.cpp
HEADERS += $$PWD/src/chinese_calendar.h

# Vendored astronomical calendar; no runtime downloads.
SOURCES += $$files($$PWD/src/third_party/sxtwl/*.cpp)
HEADERS += $$files($$PWD/src/third_party/sxtwl/*.h)
