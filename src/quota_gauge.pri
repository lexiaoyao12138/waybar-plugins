isEmpty(OMARCHY_QUOTA_GAUGE_INCLUDED) {
    OMARCHY_QUOTA_GAUGE_INCLUDED = 1
    QT += network
    INCLUDEPATH += $$PWD
    SOURCES += $$PWD/quota_gauge.cpp
    HEADERS += $$PWD/quota_gauge.h
}
