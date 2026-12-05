#include "switch_controller.h"

#include <QCommandLineParser>
#include <QCursor>
#include <QDir>
#include <QGuiApplication>
#include <QLocalServer>
#include <QLocalSocket>
#include <QLocale>
#include <QQmlApplicationEngine>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQuickWindow>
#include <QScreen>
#include <QSurfaceFormat>
#include <QTranslator>
#include <memory>
#include <vector>

using namespace Qt::StringLiterals;

namespace {
bool notifyInstance(const QString &name, bool wallpapers)
{
    QLocalSocket socket;
    socket.connectToServer(name);
    if (socket.state() != QLocalSocket::ConnectedState && !socket.waitForConnected(400))
        return false;
    socket.write(wallpapers ? "wallpapers\n" : "themes\n");
    socket.flush();
    if (socket.bytesToWrite())
        socket.waitForBytesWritten(400);
    socket.disconnectFromServer();
    return true;
}
}

int main(int argc, char **argv)
{
    auto format = QSurfaceFormat::defaultFormat();
    format.setSamples(qMax(format.samples(), 4));
    QSurfaceFormat::setDefaultFormat(format);

    QGuiApplication app(argc, argv);
    app.setApplicationName(u"kolira-quick-switch"_s);
    app.setOrganizationName(u"cbr"_s);
    app.setQuitOnLastWindowClosed(false);
    QCommandLineParser parser;
    parser.setApplicationDescription(u"Kolira Quick Switch (C++)"_s);
    parser.addHelpOption();
    const QCommandLineOption previewOption(u"preview"_s, u"Open with application disabled."_s);
    const QCommandLineOption wallpapersOption(u"wallpapers"_s, u"Browse wallpapers."_s);
    const QCommandLineOption appDirOption(u"app-dir"_s, u"Kolira application directory."_s, u"directory"_s);
    parser.addOptions({previewOption, wallpapersOption, appDirOption});
    parser.process(app);
    const bool wallpapers = parser.isSet(wallpapersOption);
    const bool preview = parser.isSet(previewOption);

    const QDir appDir(parser.isSet(appDirOption)
        ? parser.value(appDirOption) : QCoreApplication::applicationDirPath() + u"/.."_s);
    const auto hostPath = appDir.filePath(u"qml/quick-switch/HostSurface.qml"_s);
    if (!QFileInfo::exists(hostPath)) {
        qCritical().noquote() << "Quick Switch: cannot find" << hostPath;
        return 1;
    }

    const auto instanceName = u"kolira-quick-switch"_s;
    if (notifyInstance(instanceName, wallpapers))
        return 0;
    QLocalServer instance;
    if (!instance.listen(instanceName)) {
        if (notifyInstance(instanceName, wallpapers))
            return 0;
        QLocalServer::removeServer(instanceName);
        if (!instance.listen(instanceName) && notifyInstance(instanceName, wallpapers))
            return 0;
    }

    QTranslator translator;
    if (QLocale().language() == QLocale::Russian
        && translator.load(appDir.filePath(u"i18n/kolira_ru.qm"_s)))
        app.installTranslator(&translator);

    QuickSwitchController controller(preview, wallpapers);
    QQmlApplicationEngine engine;
    engine.rootContext()->setContextProperty(u"quickSwitch"_s, &controller);
    QQmlComponent component(&engine, QUrl::fromLocalFile(hostPath));
    if (component.isError()) {
        qCritical().noquote() << component.errorString();
        return 1;
    }

    QObject::connect(&instance, &QLocalServer::newConnection, &controller, [&] {
        while (auto *socket = instance.nextPendingConnection()) {
            const auto readCommand = [socket, &controller] {
                if (!socket->canReadLine())
                    return;
                const auto command = socket->readLine().trimmed();
                if (command == "themes" || command == "wallpapers")
                    controller.requestMode(command == "wallpapers");
            };
            QObject::connect(socket, &QLocalSocket::readyRead, &controller, readCommand);
            QObject::connect(socket, &QLocalSocket::disconnected, socket, &QObject::deleteLater);
            readCommand();
        }
    });

    const auto screens = app.screens();
    auto *primary = app.screenAt(QCursor::pos());
    if (!primary)
        primary = app.primaryScreen();
    std::vector<std::unique_ptr<QObject>> surfaces;
    for (qsizetype index = 0; index < screens.size(); ++index) {
        const bool interactive = screens.at(index) == primary || (!primary && index == 0);
        std::unique_ptr<QObject> surface(component.createWithInitialProperties({
            {u"screenIndex"_s, index}, {u"primary"_s, interactive}, {u"interactive"_s, interactive}
        }));
        if (!surface) {
            qCritical().noquote() << "Quick Switch: could not create a surface:" << component.errorString();
            return 1;
        }
        surfaces.push_back(std::move(surface));
    }
    if (surfaces.empty()) {
        qCritical() << "Quick Switch: no screens";
        return 1;
    }

    QObject::connect(&controller, &QuickSwitchController::closed, &app, &QCoreApplication::quit);
    QObject::connect(&app, &QGuiApplication::lastWindowClosed, &controller, &QuickSwitchController::windowsClosed);
    QObject::connect(&controller, &QuickSwitchController::overlayVisibilityChanged, &app,
                     [&surfaces](bool visible) {
        for (const auto &surface : surfaces)
            surface->setProperty("visible", visible);
    });
    QTimer::singleShot(60000, &controller, &QuickSwitchController::requestToggle);
    controller.initialize();
    return app.exec();
}
