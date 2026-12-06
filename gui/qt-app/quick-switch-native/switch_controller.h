#pragma once

#include <QProcess>
#include <QStringList>
#include <QTimer>
#include <QVariant>
#include <functional>

class QuickSwitchController : public QObject
{
    Q_OBJECT
    Q_PROPERTY(QVariantList themes MEMBER m_cards NOTIFY themesChanged)
    Q_PROPERTY(QVariantMap settings MEMBER m_settings NOTIFY settingsChanged)
    Q_PROPERTY(int index MEMBER m_index NOTIFY indexChanged)
    Q_PROPERTY(QVariantMap current READ current NOTIFY indexChanged)
    Q_PROPERTY(QString phase MEMBER m_phase NOTIFY phaseChanged)
    Q_PROPERTY(int stage MEMBER m_stage NOTIFY stageChanged)
    Q_PROPERTY(QString status MEMBER m_status NOTIFY statusChanged)
    Q_PROPERTY(QString message MEMBER m_message NOTIFY statusChanged)
    Q_PROPERTY(QStringList attention MEMBER m_attention NOTIFY statusChanged)
    Q_PROPERTY(bool previewOnly MEMBER m_previewOnly CONSTANT)
    Q_PROPERTY(bool wallpaperMode MEMBER m_wallpaperMode NOTIFY modeChanged)
    Q_PROPERTY(QString wallpaperScope MEMBER m_scope NOTIFY wallpaperScopeChanged)
    Q_PROPERTY(QString wallpaperType MEMBER m_type NOTIFY wallpaperTypesChanged)
    Q_PROPERTY(QStringList wallpaperTypes READ wallpaperTypes NOTIFY wallpaperTypesChanged)
    Q_PROPERTY(QVariantMap wallpaperPosters MEMBER m_posters NOTIFY wallpaperPostersChanged)
    Q_PROPERTY(QVariantMap themeThumbnails MEMBER m_thumbnails NOTIFY themeThumbnailsChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY phaseChanged)
    Q_PROPERTY(bool reducedMotion READ reducedMotion NOTIFY motionChanged)
    Q_PROPERTY(bool animateApply READ animateApply NOTIFY motionChanged)

public:
    QuickSwitchController(bool previewOnly, bool wallpaperMode, QObject *parent = nullptr);
    ~QuickSwitchController() override;
    void initialize();
    void requestMode(bool wallpaperMode);
    void requestToggle();
    void windowsClosed();

    Q_INVOKABLE void selectIndex(int index);
    Q_INVOKABLE void step(int delta);
    Q_INVOKABLE void selectWallpaperScope(const QString &scope);
    Q_INVOKABLE void selectWallpaperType(const QString &type);
    Q_INVOKABLE void nextWallpaperType();
    Q_INVOKABLE void cancelWallpaperDownload();
    Q_INVOKABLE void confirm();
    Q_INVOKABLE void beginApply();
    Q_INVOKABLE void finishReveal();
    Q_INVOKABLE void dismiss();
    Q_INVOKABLE void retry();
    Q_INVOKABLE void openInKolira();

signals:
    void themesChanged();
    void settingsChanged();
    void indexChanged();
    void phaseChanged();
    void stageChanged();
    void statusChanged();
    void motionChanged();
    void modeChanged();
    void wallpaperScopeChanged();
    void wallpaperTypesChanged();
    void wallpaperPostersChanged();
    void themeThumbnailsChanged();
    void overlayVisibilityChanged(bool visible);
    void closed();

private:
    struct Reply {
        bool success = false;
        QByteArray output;
        QString error;
        QVariantMap json() const;
    };
    using Callback = std::function<void(const Reply &)>;

    void run(const QString &program, const QStringList &arguments, const QByteArray &input,
             Callback callback, int timeout = 20000);
    void core(const QString &method, const QVariantMap &arguments, Callback callback, int timeout = 20000);

    QVariantMap current() const;
    QStringList wallpaperTypes() const;
    bool reducedMotion() const;
    bool animateApply() const;
    bool busy() const;
    bool canBrowse() const;
    bool applyingTheme() const;
    void setPhase(const QString &phase);
    void setStage(int stage);
    void setStatus(const QString &status);
    void fail(const QString &message);
    void hide();

    void probeMotion();
    void loadThemes();
    void warmNextThumbnail();
    void loadWallpapers();
    void updateWallpaperCards();
    void prefetchWallpapers(const QString &theme);
    void transferWallpaper(const QString &method, const QString &id);
    void startApply(const QString &name);
    void finishApply(const Reply &reply);
    void pollOperation();

    QString m_cli;
    const bool m_previewOnly;
    bool m_wallpaperMode;
    QVariantList m_cards;
    QVariantMap m_settings;
    QString m_phase;
    int m_index = 0;
    int m_stage = 0;
    QString m_status;
    QString m_message;
    QStringList m_attention;
    bool m_systemReducedMotion = true;
    bool m_motionRequested = false;
    bool m_hidden = false;
    bool m_animated = false;
    bool m_progressPending = false;
    bool m_feedPending = false;
    bool m_wallpaperEntryPending = false;
    bool m_thumbnailPending = false;
    bool m_transferPending = false;
    unsigned m_modeRevision = 0;
    QString m_scope;
    QString m_type;
    QString m_activeTheme;
    QString m_prefetchedTheme;
    QVariantMap m_wallpapers;
    QVariantMap m_posters;
    QVariantMap m_thumbnails;
    QList<QPair<QString, QString>> m_thumbnailQueue;
    QTimer m_progressPoll;
    QTimer m_wallpaperPoll;
    QTimer m_slowApply;
};
