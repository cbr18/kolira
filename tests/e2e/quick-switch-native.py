"""Drive the native Quick Switch against real KWin and Plasma in the e2e image.

Run as the friend user in a fresh container and D-Bus session. Mount the native
binary, the Rust CLI and, for video coverage, Smart Video Wallpaper Reborn.
"""

import argparse
import json
import os
from pathlib import Path
import shutil
import shlex
import subprocess
import tempfile
import time

SYSTEMCTL = """#!/bin/sh
case "$*" in
    *"stop plasma-plasmashell.service"*)
        [ -s "$KOLIRA_E2E_SHELL_PID" ] || exit 0
        pid=$(cat "$KOLIRA_E2E_SHELL_PID")
        kill -TERM "$pid" 2>/dev/null || exit 0
        for attempt in $(seq 50); do
            ps -p "$pid" -o stat= | grep -qv '^[[:space:]]*Z' || exit 0
            sleep .1
        done
        exit 1
        ;;
    *"start plasma-plasmashell.service"*)
        setsid -f sh -c 'echo "$$" >"$KOLIRA_E2E_SHELL_PID"; exec plasmashell' \
          </dev/null >>"$KOLIRA_E2E_SHELL_LOG" 2>&1
        for attempt in $(seq 100); do
            busctl --user --timeout=1s call org.kde.plasmashell /PlasmaShell org.freedesktop.DBus.Peer Ping >/dev/null 2>&1 && exit 0
            sleep .1
        done
        exit 1
        ;;
    *"is-active"*)
        busctl --user --timeout=1s call org.kde.plasmashell /PlasmaShell org.freedesktop.DBus.Peer Ping >/dev/null 2>&1
        exit $?
        ;;
esac
exit 0
"""

ACTIONS = {
    "theme": """
        if (quickSwitch.phase !== "select") return
        content.searchText = "everforest"
        if (quickSwitch.current.name !== "everforest") Qt.exit(5)
        stop()
        content.handleKey({key: Qt.Key_Return})
    """,
    "photo": """
        if (quickSwitch.phase !== "select") return
        if (quickSwitch.wallpaperScope !== "theme" || quickSwitch.wallpaperType !== "image") Qt.exit(6)
        content.searchText = "Forest Test"
        if (!quickSwitch.current.name.includes("Forest Test")) Qt.exit(7)
        stop()
        content.handleKey({key: Qt.Key_Return})
    """,
    "video": """
        if (quickSwitch.phase !== "select") return
        if (quickSwitch.wallpaperScope === "theme") {
            content.handleKey({key: Qt.Key_Backtab, modifiers: Qt.ShiftModifier})
            return
        }
        if (quickSwitch.wallpaperType !== "video") {
            content.handleKey({key: Qt.Key_Tab, modifiers: 0})
            return
        }
        content.searchText = "Video Test"
        if (!quickSwitch.current.name.includes("Video Test")) Qt.exit(8)
        if (!quickSwitch.wallpaperPosters[quickSwitch.current.id]) return
        stop()
        content.handleKey({key: Qt.Key_Return})
    """,
}


def run(command, env, timeout=30):
    try:
        process = subprocess.run(command, env=env, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired as err:
        diagnostics = (err.stderr or b"").decode(errors="replace") if isinstance(err.stderr, bytes) else err.stderr
        raise RuntimeError(f"{command} timed out:\n{diagnostics}") from err
    if process.returncode:
        raise RuntimeError(f"{command} failed ({process.returncode}):\n{process.stdout}\n{process.stderr}")
    return process.stdout


def rpc(cli, method, env):
    process = subprocess.run([cli, "core", method], input="{}", env=env,
                             capture_output=True, text=True, timeout=7)
    if process.returncode:
        raise RuntimeError(process.stdout + process.stderr)
    return json.loads(process.stdout)["data"]


def wait_for(predicate, description, timeout=30):
    limit = time.monotonic() + timeout
    last_error = None
    while time.monotonic() < limit:
        try:
            if predicate():
                return
        except (RuntimeError, subprocess.TimeoutExpired) as err:
            last_error = err
        time.sleep(.15)
    raise RuntimeError(f"Timed out waiting for {description}: {last_error}")


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(8)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def configure_shortcuts(cli, env):
    components = {}
    for mode, method in (("theme", "quick_switch.install_shortcut"),
                         ("wallpaper", "quick_switch.install_wallpaper_shortcut")):
        rpc(cli, method, env)
        name = "kolira-quick-switch.desktop" if mode == "theme" else "kolira-wallpaper-quick-switch.desktop"
        response = run(
            ["busctl", "--user", "--json=short", "call", "org.kde.kglobalaccel",
             "/kglobalaccel", "org.kde.KGlobalAccel", "getComponent", "s", name], env
        )
        components[mode] = json.loads(response)["data"][0]
        assert components[mode].startswith("/component/"), components
    return components


def invoke_shortcut(component, env):
    run(["busctl", "--user", "call", "org.kde.kglobalaccel", component,
         "org.kde.kglobalaccel.Component", "invokeShortcut", "s", "_launch"], env)


def main(binary, cli, skip_video):
    source = Path(__file__).resolve().parents[2] / "gui/qt-app"
    with tempfile.TemporaryDirectory(prefix="kolira-native-wayland-") as path:
        root = Path(path)
        qml = root / "qml/quick-switch"
        shutil.copytree(source / "qml/quick-switch", qml)
        host = qml / "HostSurface.qml"
        original = host.read_text().replace("    QuickSwitchContent {", "    QuickSwitchContent {\n        id: content")
        original = original[:original.rfind("}")]
        runtime = root / "run"
        runtime.mkdir(mode=0o700)
        shim = root / "shim"
        shim.mkdir()
        systemctl = shim / "systemctl"
        systemctl.write_text(SYSTEMCTL)
        systemctl.chmod(0o755)

        config = root / "config"
        data = root / "data"
        config.mkdir()
        library = data / "wallpapers/Kolira"
        for theme in ("glass", "everforest"):
            folder = config / "kolira/themes" / theme
            (folder / ".config").mkdir(parents=True)
            (folder / ".config/kdeglobals").write_text(
                "[General]\nAccentColor=35,116,80\n"
            )
            (folder / "theme.json").write_text(json.dumps({
                "schema": "kolira/theme@2",
                "name": theme,
                "created": "2026-12-06T00:00:00Z",
                "values": {"accent_color": "#237450"},
            }))
            (library / theme).mkdir(parents=True)
        (config / "kolira/active-profile").write_text("glass\n")
        (config / "kolira/app-preferences.json").write_text(json.dumps({
            "quick_switch": {"animation_speed": "fast", "reduced_motion": "off"},
        }))
        launcher = shim / "kolira-quick-switch"
        launcher.write_text(f"#!/bin/sh\nexec {shlex.quote(binary)} --app-dir {shlex.quote(path)} \"$@\"\n")
        launcher.chmod(0o755)
        for name in ("kolira-quick-switch.desktop", "kolira-wallpaper-quick-switch.desktop"):
            desktop = data / "applications" / name
            desktop.parent.mkdir(exist_ok=True)
            shutil.copyfile(source / "resources" / name, desktop)

        env = {
            **os.environ, "KTM_THEME_PROFILE_BIN": cli, "KTM_OFFLINE": "1", "HOME": path,
            "XDG_CONFIG_HOME": str(config), "XDG_DATA_HOME": str(data),
            "XDG_CACHE_HOME": str(root / "cache"), "XDG_RUNTIME_DIR": str(runtime), "TMPDIR": str(root),
            "XDG_SESSION_TYPE": "wayland", "XDG_CURRENT_DESKTOP": "KDE",
            "KDE_SESSION_VERSION": "6", "KDE_FULL_SESSION": "true",
            "WAYLAND_DISPLAY": "wayland-qs", "QT_QPA_PLATFORM": "wayland",
            "QT_QUICK_BACKEND": "software", "LIBGL_ALWAYS_SOFTWARE": "1",
            "EGL_PLATFORM": "surfaceless", "QT_FORCE_STDERR_LOGGING": "1",
            "QT_LOGGING_RULES": "*.info=true",
            "PATH": f"{shim}:{os.environ['PATH']}", "KOLIRA_E2E_SHELL_LOG": str(root / "shell.log"),
            "KOLIRA_E2E_SHELL_PID": str(root / "shell.pid"),
        }
        env.pop("KTM_THEME_NO_APPLY", None)
        env.pop("KWIN_COMPOSE", None)
        run(["dbus-update-activation-environment", "HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME",
             "XDG_CACHE_HOME", "XDG_RUNTIME_DIR", "WAYLAND_DISPLAY", "QT_QPA_PLATFORM",
             "QT_QUICK_BACKEND", "LIBGL_ALWAYS_SOFTWARE", "TMPDIR", "KTM_THEME_PROFILE_BIN",
             "KTM_OFFLINE", "KOLIRA_E2E_SHELL_LOG", "KOLIRA_E2E_SHELL_PID", "PATH"], env)
        photo = library / "everforest/Forest Test.png"
        movie = library / "glass/video/Video Test.mp4"
        run(["magick", "-size", "640x480", "gradient:#101e13-#455844", str(photo)], env)
        if not skip_video:
            providers = rpc(cli, "wallpaper.providers", env)
            assert any(p["available"] and "video" in p["types"] for p in providers), providers
            movie.parent.mkdir()
            run(["ffmpeg", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=12",
                 "-t", "3", "-c:v", "libx264", "-pix_fmt", "yuv420p", str(movie)], env)

        with (root / "kwin.log").open("w") as kwin_log, (root / "shell.log").open("a") as shell_log:
            kwin = subprocess.Popen(
                ["kwin_wayland", "--virtual", "--no-lockscreen", "--width", "1280", "--height", "800",
                 "--socket", "wayland-qs"], env=env, stdout=kwin_log, stderr=subprocess.STDOUT,
            )
            shell = None
            try:
                wait_for(lambda: (runtime / "wayland-qs").is_socket(), "KWin")
                shell = subprocess.Popen(["plasmashell"], env=env, stdout=shell_log, stderr=subprocess.STDOUT)
                (root / "shell.pid").write_text(f"{shell.pid}\n")
                wait_for(lambda: kwin.poll() is None and rpc(cli, "wallpaper.current_state", env),
                         "a connected Plasma desktop")
                run(["kbuildsycoca6"], env)
                components = configure_shortcuts(cli, env)
                for scenario in ("theme", "photo", "video"):
                    if scenario == "video" and skip_video:
                        break
                    host.write_text(original + """
    property bool hiddenDuringApply: false
    Connections {
        target: quickSwitch
        function onOverlayVisibilityChanged(visible) {
            if (!visible) hiddenDuringApply = true
        }
        function onClosed() {
            if (quickSwitch.wallpaperMode && !hiddenDuringApply) Qt.exit(9)
        }
    }
    Timer {
        interval: 100
        repeat: true
        running: true
        onTriggered: {
        if (quickSwitch.phase === "error") {
            console.error(quickSwitch.message)
            Qt.exit(4)
        }
        """ + ACTIONS[scenario] + """
        }
    }
}
""")
                    flags = [] if scenario == "theme" else ["--wallpapers"]
                    if scenario == "theme":
                        invoke_shortcut(components["theme"], env)
                        wait_for(lambda: (config / "kolira/active-profile").read_text().strip() == "everforest",
                                 "the theme shortcut to apply Everforest", timeout=50)
                        wait_for(lambda: not (root / "kolira-quick-switch").exists(),
                                 "the theme overlay to finish")
                    elif scenario == "photo":
                        wait_for(lambda: rpc(cli, "wallpaper.current_state", env),
                                 "the Plasma desktop after the theme restart")
                        invoke_shortcut(components["wallpaper"], env)
                        wait_for(lambda: any(item["path"] == str(photo)
                                             for item in rpc(cli, "wallpaper.current_state", env)),
                                 "the wallpaper shortcut to apply the photo")
                        wait_for(lambda: not (root / "kolira-quick-switch").exists(),
                                 "the wallpaper overlay to finish")
                    else:
                        run([binary, "--app-dir", path, *flags], env, timeout=50)
                    if scenario == "theme":
                        assert (config / "kolira/active-profile").read_text().strip() == "everforest"
                    else:
                        expected = photo if scenario == "photo" else movie
                        actual = rpc(cli, "wallpaper.current_state", env)
                        assert actual and all(item["path"] == str(expected) for item in actual), actual
                        expected_plugin = "org.kde.image" if scenario == "photo" else "luisbocanegra.smart.video.wallpaper.reborn"
                        assert all(item["plugin"] == expected_plugin for item in actual), actual
                    print(f"PASS native Wayland {scenario}", flush=True)
            except Exception:
                for name in ("kwin.log", "shell.log"):
                    lines = (root / name).read_text(errors="replace").splitlines()
                    diagnostics = [line for line in lines if "quick-switch" in line or "Code 4" in line]
                    print(f"{name}:\n" + "\n".join(diagnostics[-15:] + lines[-20:]))
                apply_log = config / "kolira/apply.log"
                if apply_log.exists():
                    print(apply_log.read_text()[-5000:])
                raise
            finally:
                if shell is not None:
                    try:
                        run([str(systemctl), "--user", "stop", "plasma-plasmashell.service"], env, timeout=8)
                    finally:
                        stop(shell)
                stop(kwin)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    parser.add_argument("cli")
    parser.add_argument("--skip-video", action="store_true")
    args = parser.parse_args()
    main(args.binary, args.cli, args.skip_video)
