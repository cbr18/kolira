"""Entry point of the Kolira Quick Switch overlay.

A separate process on purpose: the main GUI owns a single-instance socket,
the tray and the Inspector session, and the overlay must appear without
starting any of that.

Usage:
    kolira-quick-switch              # the overlay
    kolira-quick-switch --preview    # same UI, apply is disabled
"""

from __future__ import annotations

import shutil
import subprocess
import sys
from pathlib import Path

from PySide6.QtCore import QTimer, QUrl
from PySide6.QtGui import QCursor, QGuiApplication, QSurfaceFormat
from PySide6.QtNetwork import QLocalServer, QLocalSocket
from PySide6.QtQml import QQmlApplicationEngine, QQmlComponent
import PySide6.QtQuick  # noqa: F401 - register the QQuickWindow wrapper

from qml_runtime import add_system_import_paths
from quick_switch_controller import QuickSwitchController, appearance_is_busy

QML_DIR = Path(__file__).resolve().parent.parent / "qml"
HOST_SURFACE = QML_DIR / "quick-switch" / "HostSurface.qml"

# The hotkey launches the desktop entry again, so a second process must ask
# the running overlay to close instead of opening another window.
SINGLE_INSTANCE_SOCKET = "kolira-quick-switch"

IDLE_CLOSE_MS = 60_000


def _ask_running_instance_to_close(name: str, wallpaper_mode: bool = False) -> bool:
    """Ask a live overlay to close (toggle); False when nobody answers."""
    sock = QLocalSocket()
    sock.connectToServer(name)
    if not sock.waitForConnected(400):
        # Nobody is listening: do not touch an unconnected socket.
        return False
    sock.write(b"wallpapers\n" if wallpaper_mode else b"themes\n")
    sock.flush()
    if sock.bytesToWrite():
        sock.waitForBytesWritten(400)
    sock.disconnectFromServer()
    return True


def _acquire_single_instance(name: str, server: QLocalServer, wallpaper_mode: bool = False) -> bool:
    """Own the socket (True) or hand over to the running overlay (False)."""
    if _ask_running_instance_to_close(name, wallpaper_mode):
        return False
    QLocalServer.removeServer(name)  # stale socket from a crashed run
    if server.listen(name):
        return True
    # Lost a race only if someone answers now; otherwise the socket is broken
    # (e.g. a long $TMPDIR) and we simply run without the lock.
    return not _ask_running_instance_to_close(name, wallpaper_mode)


def _notify_busy() -> None:
    """Tell the user why the overlay did not open.

    The hotkey launch is silent otherwise (its stderr goes to the journal), so
    a passive desktop notification is the only visible feedback. Fire-and-forget
    and best-effort: a missing notification daemon must not matter.
    """
    message = "Kolira: тема ещё применяется, переключатель откроется после завершения"
    notify = shutil.which("notify-send")
    if notify:
        try:
            subprocess.run(
                [notify, "--app-name=Kolira", "Kolira", message],
                capture_output=True,
                timeout=5,
                check=False,
            )
        except (OSError, subprocess.SubprocessError):
            pass
    print(f"kolira-quick-switch: {message}", file=sys.stderr, flush=True)


def _primary_screen_index(app: QGuiApplication) -> int:
    """The monitor under the cursor, falling back to the primary screen."""
    screens = app.screens()
    hovered = app.screenAt(QCursor.pos())
    if hovered is not None and hovered in screens:
        return screens.index(hovered)
    primary = app.primaryScreen()
    if primary is not None and primary in screens:
        return screens.index(primary)
    return 0


def main(argv: list[str] | None = None) -> int:
    arguments = list(sys.argv if argv is None else argv)
    preview_only = "--preview" in arguments[1:]
    wallpaper_mode = "--wallpapers" in arguments[1:]
    arguments = [
        argument
        for argument in arguments
        if argument not in ("--preview", "--quick-switch", "--wallpapers")
    ]

    # Multisample the overlay surface: the card outlines (rounded corners,
    # parallelogram edges) are drawn straight to the window, and without MSAA
    # their diagonals look stair-stepped. 4× is plenty for a fullscreen layer.
    surface_format = QSurfaceFormat.defaultFormat()
    if surface_format.samples() < 4:
        surface_format.setSamples(4)
        QSurfaceFormat.setDefaultFormat(surface_format)

    app = QGuiApplication(arguments)
    app.setQuitOnLastWindowClosed(False)
    app.setApplicationName("kolira-quick-switch")
    app.setOrganizationName("cbr")

    # Toggle, not stack: a second launch closes the open overlay.
    single_instance = QLocalServer(app)
    if not _acquire_single_instance(SINGLE_INSTANCE_SOCKET, single_instance, wallpaper_mode):
        return 0
    app.aboutToQuit.connect(single_instance.close)

    # Wallpaper selection keeps its startup guard. The theme carousel can
    # show its cards and report a busy appearance lock on confirmation.
    if wallpaper_mode and not preview_only and appearance_is_busy():
        print(
            "kolira-quick-switch: an appearance operation is running; not opening",
            file=sys.stderr,
            flush=True,
        )
        _notify_busy()
        return 0

    engine = QQmlApplicationEngine()
    add_system_import_paths(engine)

    # Parent the controller to the engine: it must outlive the QML bindings,
    # otherwise interpreter shutdown destroys it first and every binding
    # re-evaluation logs "Cannot read property ... of null".
    controller = QuickSwitchController(engine, preview_only=preview_only, wallpaper_mode=wallpaper_mode)
    engine.rootContext().setContextProperty("quickSwitch", controller)
    app.aboutToQuit.connect(controller.stopMotionProbe)

    def _on_second_launch() -> None:
        def read_mode(socket):
            if socket.canReadLine():
                command = bytes(socket.readLine()).strip()
                if command in (b"themes", b"wallpapers"):
                    controller.requestMode(command == b"wallpapers")

        while single_instance.hasPendingConnections():
            socket = single_instance.nextPendingConnection()
            socket.readyRead.connect(lambda sock=socket: read_mode(sock))
            socket.disconnected.connect(socket.deleteLater)
            read_mode(socket)

    single_instance.newConnection.connect(_on_second_launch)

    component = QQmlComponent(engine, QUrl.fromLocalFile(str(HOST_SURFACE)))
    if component.isError():
        for error in component.errors():
            print(f"Quick Switch: {error.toString()}", file=sys.stderr)
        return 1

    screens = app.screens()
    primary_index = _primary_screen_index(app)
    surfaces = []
    for index, screen in enumerate(screens):
        surface = component.createWithInitialProperties(
            {
                "screenIndex": index,
                "primary": index == primary_index,
                "interactive": index == primary_index,
            }
        )
        if surface is None:
            print(
                f"Quick Switch: cannot create a surface on {screen.name()}",
                file=sys.stderr,
            )
            return 1
        surfaces.append(surface)

    controller.initialize()
    controller.closed.connect(app.quit)
    app.lastWindowClosed.connect(controller.windowsClosed)

    def set_overlay_visible(visible: bool) -> None:
        for surface in surfaces:
            surface.setProperty("visible", visible)

    controller.overlayVisibilityChanged.connect(set_overlay_visible)
    QTimer.singleShot(IDLE_CLOSE_MS, controller, controller.requestToggle)

    return app.exec()


if __name__ == "__main__":
    sys.exit(main())
