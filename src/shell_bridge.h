#pragma once

#include <QByteArray>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QVariantMap>

class ShellBridge : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString activePanel READ activePanel NOTIFY activePanelChanged)
    Q_PROPERTY(int barHeight READ barHeight NOTIFY barHeightChanged)
    Q_PROPERTY(QVariantMap clockSettings READ clockSettings NOTIFY clockSettingsChanged)
    Q_PROPERTY(QVariantMap i18nEn READ i18nEn CONSTANT)
    Q_PROPERTY(QVariantMap i18nZh READ i18nZh CONSTANT)
    Q_PROPERTY(QVariantMap localeRegistry READ localeRegistry CONSTANT)
    Q_PROPERTY(QString themeBackground READ themeBackground NOTIFY themeChanged)
    Q_PROPERTY(QString themeForeground READ themeForeground NOTIFY themeChanged)
    Q_PROPERTY(QString themeAccent READ themeAccent NOTIFY themeChanged)
    Q_PROPERTY(QString themeUrgent READ themeUrgent NOTIFY themeChanged)
    Q_PROPERTY(QString themeMuted READ themeMuted NOTIFY themeChanged)
    Q_PROPERTY(QVariantMap lastCardRect READ lastCardRect WRITE setLastCardRect NOTIFY lastCardRectChanged)

public:
    explicit ShellBridge(QObject *parent = nullptr);

    static QString resolveDataDir();
    static QString resolveI18nDir(const QString &dataDir);

    QString activePanel() const { return m_activePanel; }
    int barHeight() const { return m_barHeight; }
    QVariantMap clockSettings() const { return m_clockSettings; }
    QVariantMap i18nEn() const { return m_i18nEn; }
    QVariantMap i18nZh() const { return m_i18nZh; }
    QVariantMap localeRegistry() const { return m_localeRegistry; }

    QString themeBackground() const { return m_themeBackground; }
    QString themeForeground() const { return m_themeForeground; }
    QString themeAccent() const { return m_themeAccent; }
    QString themeUrgent() const { return m_themeUrgent; }
    QString themeMuted() const { return m_themeMuted; }
    QVariantMap lastCardRect() const { return m_lastCardRect; }
    void setLastCardRect(const QVariantMap &rect);

    QByteArray currentClockBarLine() const { return m_clockBarLine; }

    Q_INVOKABLE void openPanel(const QString &name);
    Q_INVOKABLE void closePanel();
    Q_INVOKABLE void togglePanel(const QString &name);
    Q_INVOKABLE bool switchPanel(int direction);
    Q_INVOKABLE void updateClockSettings(const QVariantMap &patch);
    Q_INVOKABLE QVariantMap calendarDate(int year, int month, int day) const;
    Q_INVOKABLE void cycleClockFormat();
    Q_INVOKABLE void openTimezonePicker();
    Q_INVOKABLE void copyToClipboard(const QString &text);
    Q_INVOKABLE void execDetached(const QString &command);
    Q_INVOKABLE void execArgv(const QStringList &argv);

signals:
    void activePanelChanged();
    void barHeightChanged();
    void clockSettingsChanged();
    void themeChanged();
    void lastCardRectChanged();
    void clockBarLineChanged(const QByteArray &line);
    void clockRefreshRequested();

private slots:
    void onClockTick();

private:
    void loadConfig();
    void saveConfig() const;
    void loadI18n();
    void loadThemeColors();
    void updateClockBar(bool scheduleNext);
    QString configFilePath() const;
    static QVariantMap readJsonObjectFile(const QString &path);
    static bool formatNeedsSeconds(const QString &format);
    static QStringList clockFormatRing(const QString &configured, const QString &configuredAlt);

    QString m_dataDir;
    QString m_activePanel;
    int m_barHeight = 36;
    QVariantMap m_clockSettings;
    QVariantMap m_i18nEn;
    QVariantMap m_i18nZh;
    QVariantMap m_localeRegistry;

    QString m_themeBackground = QStringLiteral("#1a1b26");
    QString m_themeForeground = QStringLiteral("#a9b1d6");
    QString m_themeAccent = QStringLiteral("#7aa2f7");
    QString m_themeUrgent = QStringLiteral("#f7768e");
    QString m_themeMuted = QStringLiteral("#565f89");
    QVariantMap m_lastCardRect;

    QTimer m_clockTimer;
    QByteArray m_clockBarLine;
};
