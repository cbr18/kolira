#include "switch_controller.h"

#include <QDir>
#include <QFileInfo>
#include <QJsonDocument>
#include <QStandardPaths>
#include <QUrl>
#include <utility>

using namespace Qt::StringLiterals;

namespace {
QString executable(const QString &name)
{
    const auto resolved = QStandardPaths::findExecutable(name);
    if (!resolved.isEmpty())
        return resolved;
    const auto binDir = qEnvironmentVariable("XDG_BIN_HOME", QDir::homePath() + u"/.local/bin"_s);
    const auto local = QDir(binDir).filePath(name);
    return QFileInfo(local).isExecutable() ? local : name;
}

QString text(const QVariantMap &item, const QString &key)
{
    return item.value(key).toString();
}

bool flag(const QVariantMap &item, const QString &key)
{
    return item.value(key).toBool();
}

QString localUrl(const QString &path)
{
    return path.isEmpty() ? QString() : QUrl::fromLocalFile(path).toString();
}
}

QuickSwitchController::QuickSwitchController(bool previewOnly, bool wallpaperMode, QObject *parent)
    : QObject(parent)
    , m_cli(qEnvironmentVariable("KTM_THEME_PROFILE_BIN"))
    , m_previewOnly(previewOnly)
    , m_wallpaperMode(wallpaperMode)
    , m_phase(u"loading"_s)
    , m_scope(u"theme"_s)
{
    if (m_cli.isEmpty())
        m_cli = executable(u"kolira"_s);
    m_progressPoll.setInterval(700);
    connect(&m_progressPoll, &QTimer::timeout, this, &QuickSwitchController::pollOperation);
    m_wallpaperPoll.setInterval(900);
    connect(&m_wallpaperPoll, &QTimer::timeout, this, &QuickSwitchController::loadWallpapers);
    m_slowApply.setSingleShot(true);
    m_slowApply.setInterval(45000);
    connect(&m_slowApply, &QTimer::timeout, this, [this] {
        setStatus(tr("Тема ещё применяется. Esc скроет оверлей."));
    });
}

QuickSwitchController::~QuickSwitchController()
{
    for (auto *process : findChildren<QProcess *>(QString(), Qt::FindDirectChildrenOnly)) {
        process->disconnect(this);
        if (process->state() != QProcess::NotRunning) {
            process->kill();
            process->waitForFinished(100);
        }
    }
}

QVariantMap QuickSwitchController::Reply::json() const
{
    return QJsonDocument::fromJson(output).toVariant().toMap();
}

void QuickSwitchController::run(const QString &program, const QStringList &arguments,
                                const QByteArray &input, Callback callback, int timeout)
{
    auto *process = new QProcess(this);
    auto finish = [process, callback = std::move(callback)](bool success, const QString &startError) {
        const auto diagnostics = QString::fromUtf8(process->readAllStandardError()).trimmed();
        const Reply reply{success, process->readAllStandardOutput(),
                          startError.isEmpty() ? diagnostics : startError};
        process->deleteLater();
        callback(reply);
    };
    connect(process, &QProcess::finished, this, [finish](int code, QProcess::ExitStatus status) {
        finish(code == 0 && status == QProcess::NormalExit, {});
    });
    connect(process, &QProcess::errorOccurred, this, [process, finish](QProcess::ProcessError error) {
        if (error == QProcess::FailedToStart)
            finish(false, process->errorString());
    });
    connect(process, &QProcess::started, this, [process, input] {
        if (!input.isEmpty())
            process->write(input);
        process->closeWriteChannel();
    });
    if (timeout > 0) {
        QTimer::singleShot(timeout, process, [process] {
            if (process->state() != QProcess::NotRunning)
                process->kill();
        });
    }
    process->start(program, arguments);
}

void QuickSwitchController::core(const QString &method, const QVariantMap &arguments,
                                 Callback callback, int timeout)
{
    run(m_cli, {u"core"_s, method}, QJsonDocument::fromVariant(arguments).toJson(QJsonDocument::Compact),
        [callback = std::move(callback)](const Reply &reply) {
        const auto envelope = reply.json();
        if (reply.success && (envelope.value(u"api"_s).toInt() != 1 || !flag(envelope, u"ok"_s)))
            callback({false, reply.output, QObject::tr("Invalid response from the Kolira core.")});
        else
            callback(reply);
    }, timeout);
}

void QuickSwitchController::initialize()
{
    const auto revision = ++m_modeRevision;
    if (!m_wallpaperMode)
        loadThemes();
    core(u"quick_switch.get"_s, {}, [this, revision](const Reply &reply) {
        if (revision != m_modeRevision)
            return;
        m_settings = reply.json().value(u"data"_s).toMap();
        emit settingsChanged();
        emit motionChanged();
        probeMotion();
    });
    if (!m_wallpaperMode)
        return;
    if (m_previewOnly) {
        loadWallpapers();
        return;
    }
    m_wallpaperEntryPending = true;
    core(u"operation.busy"_s, {}, [this, revision](const Reply &reply) {
        if (revision != m_modeRevision)
            return;
        m_wallpaperEntryPending = false;
        const auto data = reply.json().value(u"data"_s).toMap();
        if (reply.success && flag(data, u"busy"_s)) {
            const auto message = tr("Тема ещё применяется. Откройте переключатель после завершения.");
            QProcess::startDetached(executable(u"notify-send"_s),
                                    {u"--app-name=Kolira"_s, u"Kolira"_s, message});
            qWarning().noquote() << message;
            emit closed();
        } else {
            loadWallpapers();
        }
    }, 3000);
}

QVariantMap QuickSwitchController::current() const
{
    return m_cards.value(m_index).toMap();
}

bool QuickSwitchController::reducedMotion() const
{
    const auto mode = text(m_settings, u"reduced_motion"_s);
    return mode == u"on" || (mode != u"off" && m_systemReducedMotion);
}

bool QuickSwitchController::animateApply() const
{
    return m_settings.value(u"apply_animation"_s, true).toBool() && !reducedMotion();
}

bool QuickSwitchController::busy() const
{
    return m_phase == u"closing" || m_phase == u"applying" || m_phase == u"revealing";
}

bool QuickSwitchController::canBrowse() const
{
    return m_phase == u"select";
}

bool QuickSwitchController::applyingTheme() const
{
    return m_phase == u"applying" && !m_wallpaperMode;
}

void QuickSwitchController::setPhase(const QString &phase)
{
    if (m_phase != phase) {
        m_phase = phase;
        emit phaseChanged();
    }
}

void QuickSwitchController::setStage(int stage)
{
    if (m_stage != stage) {
        m_stage = stage;
        emit stageChanged();
    }
}

void QuickSwitchController::setStatus(const QString &status)
{
    if (m_status != status) {
        m_status = status;
        emit statusChanged();
    }
}

void QuickSwitchController::fail(const QString &message)
{
    m_attention.clear();
    m_message = message;
    emit statusChanged();
    setPhase(u"error"_s);
    if (std::exchange(m_hidden, false))
        emit overlayVisibilityChanged(true);
}

void QuickSwitchController::hide()
{
    if (!std::exchange(m_hidden, true))
        emit overlayVisibilityChanged(false);
}

void QuickSwitchController::probeMotion()
{
    if (m_motionRequested || m_settings.value(u"reduced_motion"_s, u"system"_s).toString() != u"system")
        return;
    m_motionRequested = true;
    run(u"kreadconfig6"_s,
        {u"--file"_s, u"kdeglobals"_s, u"--group"_s, u"KDE"_s, u"--key"_s, u"AnimationDurationFactor"_s},
        {}, [this](const Reply &reply) {
        bool number = false;
        const auto factor = reply.output.trimmed().toDouble(&number);
        m_systemReducedMotion = reply.success && number && factor <= 0;
        emit motionChanged();
    }, 5000);
}

void QuickSwitchController::loadThemes()
{
    const auto revision = m_modeRevision;
    core(u"quick_switch.cards"_s, {}, [this, revision](const Reply &reply) {
        if (m_wallpaperMode || revision != m_modeRevision)
            return;
        const auto envelope = reply.json();
        if (!reply.success) {
            const auto error = envelope.value(u"error"_s, reply.error).toString();
            fail(tr("Не удалось прочитать список тем: {error}").replace(u"{error}"_s, error));
            return;
        }
        m_cards = envelope.value(u"data"_s).toMap().value(u"themes"_s).toList();
        m_thumbnailQueue.clear();
        m_thumbnails.clear();
        m_index = 0;
        for (qsizetype index = 0; index < m_cards.size(); ++index) {
            const auto card = m_cards.at(index).toMap();
            if (flag(card, u"active"_s))
                m_index = static_cast<int>(index);
            const auto preview = card.value(u"preview"_s).toMap();
            if (!preview.isEmpty() && text(card, u"thumbPath"_s).isEmpty())
                m_thumbnailQueue.append({text(card, u"name"_s), text(preview, u"revision"_s)});
        }
        setPhase(u"select"_s);
        emit themesChanged();
        emit indexChanged();
        emit themeThumbnailsChanged();
        warmNextThumbnail();
    });
}

void QuickSwitchController::warmNextThumbnail()
{
    if (m_wallpaperMode || m_thumbnailPending || m_thumbnailQueue.isEmpty())
        return;
    m_thumbnailPending = true;
    const auto modeRevision = m_modeRevision;
    const auto [name, imageRevision] = m_thumbnailQueue.takeFirst();
    core(u"quick_switch.thumbnail"_s, {{u"name"_s, name}}, [this, modeRevision, name, imageRevision](const Reply &reply) {
        m_thumbnailPending = false;
        if (reply.success && modeRevision == m_modeRevision) {
            const auto data = reply.json().value(u"data"_s).toMap();
            const auto url = localUrl(text(data, u"path"_s));
            if (!url.isEmpty() && text(data, u"revision"_s) == imageRevision) {
                m_thumbnails.insert(name, url);
                emit themeThumbnailsChanged();
            }
        }
        warmNextThumbnail();
    });
}

QStringList QuickSwitchController::wallpaperTypes() const
{
    QStringList types;
    for (const auto &value : m_wallpapers.value(u"providers"_s).toList()) {
        for (const auto &type : value.toMap().value(u"types"_s).toStringList()) {
            if (!types.contains(type))
                types.append(type);
        }
    }
    return types;
}

void QuickSwitchController::loadWallpapers()
{
    if (!m_wallpaperMode || (m_phase != u"loading" && !canBrowse()) || m_feedPending || m_wallpaperEntryPending)
        return;
    m_feedPending = true;
    const auto scope = m_scope;
    const auto revision = m_modeRevision;
    core(u"wallpaper.model"_s, {{u"scope"_s, scope}}, [this, scope, revision](const Reply &reply) {
        m_feedPending = false;
        if (!m_wallpaperMode || (m_phase != u"loading" && !canBrowse()))
            return;
        if (scope != m_scope || revision != m_modeRevision) {
            loadWallpapers();
            return;
        }
        const auto envelope = reply.json();
        if (!reply.success) {
            fail(envelope.value(u"error"_s, tr("Could not read the wallpaper collection.")).toString());
            return;
        }
        const auto model = envelope.value(u"data"_s).toMap();
        if (model != m_wallpapers) {
            m_wallpapers = model;
            const auto types = wallpaperTypes();
            if (!types.contains(m_type)) {
                m_type = types.value(0);
                bool found = false;
                for (const auto &value : model.value(u"items"_s).toList()) {
                    const auto item = value.toMap();
                    if (flag(item, u"hidden"_s))
                        continue;
                    if (!found)
                        m_type = text(item, u"type"_s);
                    found = true;
                    if (flag(item, u"active"_s)) {
                        m_type = text(item, u"type"_s);
                        break;
                    }
                }
            }
            emit wallpaperTypesChanged();
            updateWallpaperCards();
        }
        setPhase(u"select"_s);
        if (scope == u"theme")
            prefetchWallpapers(text(model, u"theme"_s));

        bool pending = flag(model, u"posters_pending"_s);
        for (const auto &value : model.value(u"items"_s).toList())
            pending |= text(value.toMap().value(u"download"_s).toMap(), u"status"_s) == u"running";
        if (pending && !m_wallpaperPoll.isActive())
            m_wallpaperPoll.start();
        else if (!pending)
            m_wallpaperPoll.stop();
    });
}

void QuickSwitchController::updateWallpaperCards()
{
    const auto previous = text(current(), u"id"_s);
    QVariantList cards;
    QVariantMap posters;
    int selected = -1;
    int active = -1;
    m_activeTheme = text(m_wallpapers, u"active_theme"_s);
    if (m_scope == u"all" || m_activeTheme == text(m_wallpapers, u"theme"_s)) {
        for (const auto &value : m_wallpapers.value(u"items"_s).toList()) {
            auto card = value.toMap();
            if (text(card, u"type"_s) != m_type || flag(card, u"hidden"_s)
                || text(card, u"local_path"_s).isEmpty() || !flag(card, u"provider_available"_s))
                continue;
            const auto id = text(card, u"id"_s);
            if (id == previous)
                selected = cards.size();
            if (active < 0 && flag(card, u"active"_s))
                active = cards.size();
            card.insert(u"name"_s, card.value(u"title"_s));
            const auto poster = localUrl(text(card, u"poster_path"_s));
            card.insert(u"poster"_s, poster);
            posters.insert(id, poster);
            cards.append(card);
        }
    }
    bool sameCards = cards.size() == m_cards.size();
    for (qsizetype i = 0; sameCards && i < cards.size(); ++i)
        sameCards = cards.at(i).toMap().value(u"id"_s) == m_cards.at(i).toMap().value(u"id"_s);
    m_index = selected >= 0 ? selected : qMax(0, active);
    m_cards = std::move(cards);
    if (posters != m_posters) {
        m_posters = std::move(posters);
        emit wallpaperPostersChanged();
    }
    if (!sameCards)
        emit themesChanged();
    emit indexChanged();
}

void QuickSwitchController::prefetchWallpapers(const QString &theme)
{
    if (theme.isEmpty() || theme == m_prefetchedTheme)
        return;
    m_prefetchedTheme = theme;
    const auto revision = m_modeRevision;
    core(u"wallpaper.prefetch"_s, {{u"theme"_s, theme}}, [this, revision](const Reply &reply) {
        const auto data = reply.json().value(u"data"_s).toMap();
        if (reply.success && revision == m_modeRevision && m_scope == u"theme"
            && (!data.value(u"started"_s).toList().isEmpty() || !data.value(u"running"_s).toList().isEmpty()))
            loadWallpapers();
    });
}

void QuickSwitchController::transferWallpaper(const QString &method, const QString &id)
{
    if (m_transferPending)
        return;
    m_transferPending = true;
    const auto revision = m_modeRevision;
    core(method, {{u"theme"_s, m_activeTheme}, {u"id"_s, id}}, [this, revision](const Reply &reply) {
        m_transferPending = false;
        if (!m_wallpaperMode || revision != m_modeRevision)
            return;
        if (!reply.success)
            fail(reply.json().value(u"error"_s, tr("Wallpaper download action failed.")).toString());
        else
            loadWallpapers();
    });
}

void QuickSwitchController::selectIndex(int index)
{
    if (!canBrowse() || index < 0 || index >= m_cards.size() || m_index == index)
        return;
    m_index = index;
    emit indexChanged();
    setStatus({});
}

void QuickSwitchController::step(int delta)
{
    if (!m_cards.isEmpty()) {
        const auto count = m_cards.size();
        selectIndex(((m_index + delta) % count + count) % count);
    }
}

void QuickSwitchController::selectWallpaperScope(const QString &scope)
{
    if (!m_wallpaperMode || !canBrowse() || scope == m_scope || (scope != u"theme" && scope != u"all"))
        return;
    m_scope = scope;
    emit wallpaperScopeChanged();
    setPhase(u"loading"_s);
    loadWallpapers();
}

void QuickSwitchController::selectWallpaperType(const QString &type)
{
    if (m_wallpaperMode && canBrowse() && m_type != type && wallpaperTypes().contains(type)) {
        m_type = type;
        emit wallpaperTypesChanged();
        updateWallpaperCards();
    }
}

void QuickSwitchController::nextWallpaperType()
{
    const auto types = wallpaperTypes();
    const auto index = types.indexOf(m_type);
    if (index >= 0)
        selectWallpaperType(types.at((index + 1) % types.size()));
}

void QuickSwitchController::cancelWallpaperDownload()
{
    const auto item = current();
    if (m_wallpaperMode && !m_previewOnly
        && text(item.value(u"download"_s).toMap(), u"status"_s) == u"running")
        transferWallpaper(u"wallpaper.cancel"_s, text(item, u"id"_s));
}

void QuickSwitchController::confirm()
{
    const auto item = current();
    const auto name = text(item, u"name"_s);
    if (!canBrowse() || m_previewOnly || name.isEmpty())
        return;
    if (m_wallpaperMode) {
        const auto id = text(item, u"id"_s);
        if (text(item, u"local_path"_s).isEmpty()) {
            const auto source = item.value(u"source"_s).toMap();
            const auto download = item.value(u"download"_s).toMap();
            if (text(source, u"kind"_s) == u"remote" && text(download, u"status"_s) != u"running")
                transferWallpaper(u"wallpaper.download"_s, id);
        } else if (!flag(item, u"provider_available"_s)) {
            fail(tr("Video wallpapers need the Smart Video Wallpaper Reborn plugin — "
                    "install it from Kolira → Dependencies."));
        } else {
            startApply(id);
        }
        return;
    }
    setStatus({});
    setStage(0);
    if (animateApply())
        setPhase(u"closing"_s);
    else
        startApply(name);
}

void QuickSwitchController::beginApply()
{
    if (m_phase == u"closing")
        startApply(text(current(), u"name"_s));
}

void QuickSwitchController::startApply(const QString &name)
{
    if (name.isEmpty()) {
        fail(tr("Не выбрана тема"));
        return;
    }
    m_animated = animateApply();
    setPhase(u"applying"_s);
    qInfo().noquote() << "quick-switch apply.start" << name;
    const auto callback = [this](const Reply &reply) { finishApply(reply); };
    if (m_wallpaperMode) {
        hide();
        const auto args = m_scope == u"all"
            ? QStringList{u"wallpaper"_s, u"apply-library"_s, name}
            : QStringList{u"wallpaper"_s, u"apply"_s, m_activeTheme, name};
        run(m_cli, args, {}, callback, 0);
    } else {
        m_slowApply.start();
        m_progressPoll.start();
        core(u"quick_switch.apply"_s, {{u"name"_s, name}}, callback, 0);
    }
}

void QuickSwitchController::finishApply(const Reply &reply)
{
    m_slowApply.stop();
    m_progressPoll.stop();
    const auto envelope = reply.json();
    qInfo().noquote() << "quick-switch apply.finished" << reply.success << reply.error;
    if (!reply.success || envelope.isEmpty()) {
        const auto fallback = reply.error.isEmpty() ? tr("Применение не удалось") : reply.error;
        fail(envelope.value(u"error"_s, fallback).toString());
        return;
    }
    if (m_wallpaperMode) {
        emit closed();
        return;
    }
    const auto result = envelope.value(u"data"_s).toMap();
    const auto outcome = text(result, u"outcome"_s);
    if (outcome == u"busy") {
        setStatus(tr("Другая смена оформления ещё идёт. Нажмите Enter, чтобы повторить."));
        setPhase(u"select"_s);
    } else if (outcome == u"attention") {
        m_attention.clear();
        for (const auto &value : result.value(u"missing"_s).toList()) {
            const auto resource = value.toMap();
            m_attention.append(tr("Нет ресурса: {name} ({field})")
                .replace(u"{name}"_s, text(resource, u"name"_s))
                .replace(u"{field}"_s, text(resource, u"field"_s)));
        }
        for (const auto &value : result.value(u"dependencies"_s).toList())
            m_attention.append(tr("Зависимость: {name}").replace(u"{name}"_s, text(value.toMap(), u"name"_s)));
        setStatus(tr("Тема требует внимания"));
        setPhase(u"attention"_s);
    } else if (outcome == u"applied") {
        setStage(2);
        setStatus(tr("Готово"));
        if (m_animated && !m_hidden)
            setPhase(u"revealing"_s);
        else
            emit closed();
    } else {
        fail(tr("Применение не удалось"));
    }
}

void QuickSwitchController::pollOperation()
{
    if (!applyingTheme() || m_progressPending)
        return;
    m_progressPending = true;
    core(u"operation.list"_s, {{u"limit"_s, 1}}, [this](const Reply &reply) {
        m_progressPending = false;
        if (!reply.success || !applyingTheme())
            return;
        const auto data = reply.json().value(u"data"_s).toMap();
        const auto record = data.value(u"operations"_s).toList().value(0).toMap();
        if (text(record, u"profile"_s) != text(current(), u"name"_s))
            return;
        const auto state = text(record, u"state"_s);
        if (state == u"preparing")
            setStage(0);
        else if (state == u"applying" || state == u"recovering")
            setStage(1);
    });
}

void QuickSwitchController::requestMode(bool wallpaperMode)
{
    if (wallpaperMode == m_wallpaperMode) {
        requestToggle();
        return;
    }
    if (busy())
        return;
    m_wallpaperEntryPending = false;
    m_wallpaperPoll.stop();
    m_wallpaperMode = wallpaperMode;
    m_scope = u"theme"_s;
    m_type.clear();
    m_prefetchedTheme.clear();
    m_wallpapers.clear();
    m_posters.clear();
    m_cards.clear();
    m_index = 0;
    m_attention.clear();
    m_message.clear();
    setStatus({});
    setStage(0);
    setPhase(u"loading"_s);
    emit modeChanged();
    emit wallpaperScopeChanged();
    emit wallpaperTypesChanged();
    emit wallpaperPostersChanged();
    emit themesChanged();
    emit indexChanged();
    initialize();
}

void QuickSwitchController::requestToggle()
{
    if (m_phase != u"applying")
        emit closed();
}

void QuickSwitchController::windowsClosed()
{
    if (m_phase == u"applying")
        hide();
    else
        emit closed();
}

void QuickSwitchController::dismiss()
{
    if (m_phase != u"applying")
        emit closed();
    else if (!m_slowApply.isActive())
        hide();
}

void QuickSwitchController::finishReveal()
{
    if (m_phase == u"revealing")
        emit closed();
}

void QuickSwitchController::retry()
{
    m_message.clear();
    m_attention.clear();
    setStatus({});
    setStage(0);
    if (m_wallpaperMode || !m_cards.isEmpty()) {
        setPhase(u"select"_s);
        if (m_wallpaperMode)
            loadWallpapers();
    } else {
        setPhase(u"loading"_s);
        loadThemes();
    }
}

void QuickSwitchController::openInKolira()
{
    QProcess::startDetached(executable(u"kolira-gui"_s), {});
    emit closed();
}
