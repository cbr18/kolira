"""Quick Switch: controller state machine, apply and QML smoke test.

The overlay is a separate process, so the controller is tested directly and
the QML is loaded offscreen with the real controller behind it.
"""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

PROJECT_ROOT = Path(__file__).resolve().parents[1]
SRC_DIR = PROJECT_ROOT / "src"
if str(SRC_DIR) not in sys.path:
    sys.path.insert(0, str(SRC_DIR))

import quick_switch_controller as qs  # noqa: E402

CARDS = {
    "active": "b",
    "themes": [
        {"name": "a", "accent": "#111111", "swatches": ["#111111"], "active": False,
         "preview": None, "hasPreview": False},
        {"name": "b", "accent": "#22ff88", "swatches": ["#22ff88"], "active": True,
         "preview": {"path": "/tmp/none.png", "revision": "1-1"}, "hasPreview": False},
        {"name": "c", "accent": "#3344ff", "swatches": ["#3344ff"], "active": False},
    ],
}

SETTINGS = {
    "enabled": True,
    "hotkey": "Meta+K",
    "card_shape": "rounded",
    "card_scale": 1.0,
    "dim": 0.72,
    "glow": True,
    "animation_speed": "standard",
    "apply_animation": True,
    "reduced_motion": "off",
}

APPLIED = '{"api":1,"ok":true,"data":{"outcome":"applied"}}'


@pytest.fixture()
def controller(monkeypatch):
    """A controller whose core calls are answered from fixtures."""

    def fake_request(method, **_kwargs):
        if method == "quick_switch.get":
            return dict(SETTINGS)
        if method == "quick_switch.cards":
            return dict(CARDS)
        raise AssertionError(f"unexpected core call: {method}")

    monkeypatch.setattr(qs, "core_request", fake_request)
    instance = qs.QuickSwitchController()
    yield instance
    instance.deleteLater()


def test_initialize_selects_the_active_theme(controller) -> None:
    controller.initialize()
    assert controller.phase == "select"
    assert [theme["name"] for theme in controller.themes] == ["a", "b", "c"]
    assert controller.index == 1
    assert controller.current["name"] == "b"
    assert controller.settings["card_shape"] == "rounded"


def test_selection_never_touches_the_system(controller) -> None:
    controller.initialize()
    controller.step(1)
    assert controller.index == 2
    controller.step(1)
    assert controller.index == 0  # wraps
    assert controller.phase == "select"


def test_wallpaper_quick_switch_lists_only_ready_items(controller, monkeypatch) -> None:
    controller._wallpaper_mode = True
    controller._wallpaper_data = {
        "theme": "b",
        "active_theme": "b",
        "providers": [{"types": ["image", "video"]}],
        "items": [
            {"id": "still", "title": "Still", "type": "image", "active": True,
             "local_path": "/tmp/still.jpg", "provider_available": True},
            # Not downloaded yet: stays in the full GUI only.
            {"id": "pending", "title": "Pending", "type": "image",
             "source": {"kind": "remote"}},
            {"id": "clip", "title": "Clip", "type": "video",
             "source": {"kind": "remote"}, "provider_available": True,
             "local_path": "/tmp/verified.webm"},
        ],
    }
    requested = []
    monkeypatch.setattr(controller, "_wallpaper_transfer", lambda method, item: requested.append((method, item)))
    monkeypatch.setattr(controller, "_start_apply", lambda item: requested.append(("apply", item)))
    controller._set_phase("select")
    controller.selectWallpaperType("image")
    # Only the ready image is offered; the not-downloaded one is GUI-only.
    assert [card["id"] for card in controller._themes] == ["still"]
    controller.nextWallpaperType()
    assert controller.current["id"] == "clip"
    assert requested == []
    controller.confirm()
    assert requested == [("apply", "clip")]


def test_library_poster_updates_without_rebuilding_the_carousel(controller, monkeypatch, qtbot) -> None:
    controller._wallpaper_mode = True
    controller._set_phase("select")
    requested = []
    monkeypatch.setattr(controller, "_load_wallpapers", lambda: requested.append(controller.wallpaperScope))
    controller.selectWallpaperScope("all")
    assert requested == ["all"]
    controller._wallpaper_type = "video"
    controller._wallpaper_data = {"items": [
        {"id": str(i), "title": f"Clip {i}", "type": "video",
         "local_path": f"/tmp/{i}.mp4", "provider_available": True}
        for i in range(2)
    ]}
    controller._update_wallpaper_cards()
    controller._set_phase("select")
    controller.selectIndex(1)
    with qtbot.assertNotEmitted(controller.themesChanged), qtbot.waitSignal(controller.wallpaperPostersChanged):
        controller._wallpaper_data["items"][1]["poster"] = "file:///tmp/frame.jpg"
        controller._update_wallpaper_cards()
    assert controller.index == 1
    assert controller.wallpaperPosters["1"] == "file:///tmp/frame.jpg"


@pytest.mark.parametrize("exit_code", [0, 1])
def test_wallpaper_apply_hides_before_start_and_survives_until_result(
    controller, monkeypatch, tmp_path, qtbot, exit_code
) -> None:
    from PySide6.QtCore import QProcess

    stub = tmp_path / "kolira"
    complete = tmp_path / "complete"
    stub.write_text(
        "#!/bin/sh\n"
        'test "$*" = "wallpaper apply b still" || exit 2\n'
        'while [ ! -f "$KOLIRA_TEST_COMPLETE" ]; do sleep .05; done\n'
        + ("echo '{}'\n" if exit_code == 0 else "echo 'Wallpaper failed' >&2\n")
        + f"exit {exit_code}\n"
    )
    stub.chmod(0o755)
    monkeypatch.setenv("KOLIRA_TEST_COMPLETE", str(complete))
    monkeypatch.setattr(qs, "resolve_cli_bin", lambda: str(stub))
    controller._wallpaper_mode = True
    controller._wallpaper_data = {
        "theme": "b",
        "active_theme": "b",
        "providers": [{"types": ["image"]}],
        "items": [
            {"id": "still", "type": "image", "title": "Still",
             "local_path": "/tmp/still.jpg", "provider_available": True},
        ],
    }
    controller._set_phase(qs.SELECT)
    controller.selectWallpaperType("image")

    phases = []
    visibility = []
    closed = []
    controller.phaseChanged.connect(lambda: phases.append(controller.phase))
    controller.closed.connect(lambda: closed.append(True))

    def record_visibility(visible):
        process = controller._apply_process
        visibility.append((visible, process.state() if process else None))

    controller.overlayVisibilityChanged.connect(record_visibility)
    try:
        controller.confirm()
        assert visibility == [(False, QProcess.NotRunning)]
        assert phases == [qs.APPLYING]
        assert not controller._poll.isActive()
        assert not controller._slow_apply.isActive()
        process = controller._apply_process
        qtbot.waitUntil(lambda: process.state() == QProcess.Running)
        controller.windowsClosed()
        controller.requestToggle()
        assert closed == []
        assert process.state() == QProcess.Running
    finally:
        complete.touch()
        qtbot.waitUntil(lambda: controller._apply_process is None)

    if exit_code == 0:
        assert closed == [True]
        assert phases == [qs.APPLYING]
        assert visibility == [(False, QProcess.NotRunning)]
    else:
        assert closed == []
        assert phases == [qs.APPLYING, qs.ERROR]
        assert visibility == [(False, QProcess.NotRunning), (True, None)]
        assert controller.message == "Wallpaper failed"


def test_wallpaper_progress_updates_do_not_rebuild_the_carousel(controller, monkeypatch) -> None:
    controller._wallpaper_mode = True
    controller._wallpaper_data = {
        "theme": "b",
        "active_theme": "b",
        "providers": [{"types": ["image"]}],
        "items": [
            {"id": "still", "title": "Still", "type": "image", "active": True,
             "local_path": "/tmp/still.jpg", "provider_available": True},
        ],
    }
    controller._set_phase("select")
    controller.selectWallpaperType("image")

    themes: list[int] = []
    indexes: list[int] = []
    controller.themesChanged.connect(lambda: themes.append(1))
    controller.indexChanged.connect(lambda: indexes.append(1))

    # Same visible set, only a progress field changes: the model must NOT be
    # rebuilt (that would reset the carousel and make the wallpapers flip).
    controller._wallpaper_data["items"][0]["download"] = {"status": "ready", "received": 10}
    controller._update_wallpaper_cards()
    assert themes == []
    assert indexes

    # A new ready item appears: the set changes, so the model is rebuilt once.
    controller._wallpaper_data["items"].append(
        {"id": "second", "title": "Second", "type": "image",
         "local_path": "/tmp/second.jpg", "provider_available": True})
    controller._update_wallpaper_cards()
    assert themes == [1]
    assert [card["id"] for card in controller._themes] == ["still", "second"]


def test_apply_blockers_are_shown(controller, monkeypatch, tmp_path, qtbot) -> None:
    stub = tmp_path / "kolira"
    stub.write_text(
        "#!/bin/sh\n"
        'test "$*" = "core quick_switch.apply" && cat >/dev/null || exit 2\n'
        """echo '{"api":1,"ok":true,"data":{"outcome":"attention","dependencies":[{"name":"Papirus"}]}}'\n"""
    )
    stub.chmod(0o755)
    monkeypatch.setenv("KTM_THEME_PROFILE_BIN", str(stub))
    controller.initialize()
    controller.confirm()
    assert controller.phase == qs.CLOSING
    controller.beginApply()
    qtbot.waitUntil(lambda: controller.phase == qs.ATTENTION)
    assert any("Papirus" in line for line in controller.attention)


def test_busy_apply_preserves_selection_for_enter_retry(
    controller, monkeypatch, tmp_path, qtbot
) -> None:
    stub = tmp_path / "kolira"
    requests = tmp_path / "requests"
    stub.write_text(
        "#!/bin/sh\n"
        'test "$*" = "core quick_switch.apply" || exit 2\n'
        'cat >> "$KOLIRA_TEST_REQUESTS"\n'
        'echo >> "$KOLIRA_TEST_REQUESTS"\n'
        'if [ "$(wc -l < "$KOLIRA_TEST_REQUESTS")" -eq 1 ]; then\n'
        """    echo '{"api":1,"ok":true,"data":{"outcome":"busy"}}'\n"""
        f"else\n    echo '{APPLIED}'\nfi\n"
    )
    stub.chmod(0o755)
    monkeypatch.setenv("KTM_THEME_PROFILE_BIN", str(stub))
    monkeypatch.setenv("KOLIRA_TEST_REQUESTS", str(requests))
    controller.initialize()
    controller.step(1)
    assert not requests.exists()
    controller.confirm()
    controller.beginApply()
    qtbot.waitUntil(lambda: controller.phase == qs.SELECT)
    assert controller.current["name"] == "c"
    assert "Enter" in controller.status
    controller.confirm()
    controller.beginApply()
    qtbot.waitUntil(lambda: controller.phase == qs.REVEALING)
    assert requests.read_text().splitlines() == ['{"name": "c"}', '{"name": "c"}']


def test_blocking_lines_cover_missing_and_dependencies_only() -> None:
    lines = qs.QuickSwitchController._blocking_lines(
        {
            "missing": [{"field": "icon_theme", "name": "Papirus"}],
            "dependencies": [{"name": "kvantum"}],
            "actions": [{"title": "It is recommended to restart these programs."}],
        }
    )
    # Restart prompts never block: Quick Switch does not restart applications.
    assert lines == ["Нет ресурса: Papirus (icon_theme)", "Зависимость: kvantum"]
    assert qs.QuickSwitchController._blocking_lines({}) == []


@pytest.mark.parametrize("exit_code", [0, 1])
def test_slow_apply_survives_hiding_the_overlay(
    controller, monkeypatch, tmp_path, qtbot, exit_code
) -> None:
    from PySide6.QtCore import QProcess

    stub = tmp_path / "kolira"
    complete = tmp_path / "complete"
    stub.write_text(
        "#!/bin/sh\n"
        'while [ ! -f "$KOLIRA_TEST_COMPLETE" ]; do sleep .05; done\n'
        f"echo '{APPLIED}'\n"
        f"exit {exit_code}\n"
    )
    stub.chmod(0o755)
    monkeypatch.setenv("KOLIRA_TEST_COMPLETE", str(complete))
    monkeypatch.setenv("KTM_THEME_PROFILE_BIN", str(stub))
    controller._poll.setInterval(10_000)
    controller.initialize()
    closed = []
    visibility = []
    controller.closed.connect(lambda: closed.append(True))
    controller.overlayVisibilityChanged.connect(visibility.append)
    assert not controller._slow_apply.isActive()
    controller._start_apply("b")
    assert controller._slow_apply.isActive()
    process = controller._apply_process
    qtbot.waitUntil(lambda: process.state() == QProcess.Running)
    controller.requestToggle()
    controller.dismiss()
    assert closed == []
    assert visibility == []
    controller._slow_apply.stop()
    controller._show_slow_apply()
    assert "ещё применяется" in controller.status
    controller.dismiss()
    assert visibility == [False]
    assert closed == []
    assert process.state() == QProcess.Running
    complete.touch()
    qtbot.waitUntil(lambda: controller.phase != qs.APPLYING)
    assert controller._apply_process is None
    if exit_code == 0:
        assert controller.phase == qs.REVEALING
        assert closed == [True]
    else:
        assert controller.phase == qs.ERROR
        assert visibility == [False, True]
        assert closed == []


def test_apply_start_error_leaves_the_applying_screen(controller, monkeypatch, tmp_path, qtbot) -> None:
    monkeypatch.setenv("KTM_THEME_PROFILE_BIN", str(tmp_path / "missing"))
    controller.initialize()
    controller._start_apply("b")
    qtbot.waitUntil(lambda: controller.phase == qs.ERROR)
    assert controller._apply_process is None
    assert not controller._poll.isActive()
    assert not controller._slow_apply.isActive()


def test_progress_reuses_one_lightweight_query(controller, monkeypatch, tmp_path, qtbot) -> None:
    from PySide6.QtCore import QProcess

    stub = tmp_path / "kolira"
    request = tmp_path / "request"
    complete = tmp_path / "complete"
    stub.write_text(
        "#!/bin/sh\n"
        'printf "%s %s " "$1" "$2" >> "$KOLIRA_TEST_REQUEST"\n'
        'cat >> "$KOLIRA_TEST_REQUEST"\n'
        'while [ ! -f "$KOLIRA_TEST_COMPLETE" ]; do sleep .05; done\n'
    )
    stub.chmod(0o755)
    monkeypatch.setenv("KOLIRA_TEST_REQUEST", str(request))
    monkeypatch.setenv("KOLIRA_TEST_COMPLETE", str(complete))
    controller._operation_query.setProgram(str(stub))
    controller._poll_operation()
    qtbot.waitUntil(lambda: request.exists() and request.read_text().endswith("}"))
    controller._poll_operation()
    assert request.read_text() == 'core operation.list {"limit": 1}'
    complete.touch()
    qtbot.waitUntil(lambda: controller._operation_query.state() == QProcess.NotRunning)


def test_preview_mode_never_starts_a_transaction(controller) -> None:
    controller._preview_only = True
    controller.initialize()
    controller.confirm()
    assert controller.phase == "select"


def test_reduced_motion_follows_the_settings(controller) -> None:
    controller.initialize()
    assert controller.reducedMotion is False
    controller._settings = {**SETTINGS, "reduced_motion": "on"}
    assert controller.reducedMotion is True
    controller._settings = {**SETTINGS, "reduced_motion": "off"}
    assert controller.reducedMotion is False


def test_disabled_apply_animation_skips_closing(controller, monkeypatch) -> None:
    controller.initialize()
    controller._settings["apply_animation"] = False
    started = []
    monkeypatch.setattr(controller, "_start_apply", started.append)

    controller.confirm()

    assert started == ["b"]
    assert controller.phase == qs.SELECT


def test_system_motion_is_read_asynchronously(controller, monkeypatch, tmp_path, qtbot) -> None:
    stub = tmp_path / "kreadconfig6"
    stub.write_text("#!/bin/sh\nsleep 0.1\necho 1\n")
    stub.chmod(0o755)
    monkeypatch.setenv("PATH", f"{tmp_path}:/usr/bin")
    controller.initialize()
    controller._settings["reduced_motion"] = "system"

    controller._probe_system_motion()

    assert controller._motion_probe is not None
    assert controller.phase == qs.SELECT
    assert controller.reducedMotion
    qtbot.waitUntil(lambda: controller._motion_probe is None)
    assert not controller.reducedMotion


def test_wallpaper_prefetch_runs_once_in_the_background(
    controller, monkeypatch, tmp_path, qtbot
) -> None:
    stub = tmp_path / "kolira"
    requests = tmp_path / "requests"
    stub.write_text(
        "#!/bin/sh\n"
        'test "$*" = "core wallpaper.prefetch" || exit 2\n'
        'cat >> "$KOLIRA_TEST_REQUESTS"\n'
        """echo '{"api":1,"ok":true,"data":{"started":["photo"]}}'\n"""
    )
    stub.chmod(0o755)
    monkeypatch.setenv("KTM_THEME_PROFILE_BIN", str(stub))
    monkeypatch.setenv("KOLIRA_TEST_REQUESTS", str(requests))
    reloads = []
    monkeypatch.setattr(controller, "_load_wallpapers", lambda: reloads.append(True))

    controller._prefetch_wallpapers("b")
    controller._prefetch_wallpapers("b")

    qtbot.waitUntil(lambda: reloads == [True])
    assert requests.read_text() == '{"theme": "b"}'


def test_cards_feed_shape_matches_the_core_contract(controller) -> None:
    controller.initialize()
    theme = controller.themes[1]
    assert theme["accent"] == "#22ff88"
    assert theme["swatches"] == ["#22ff88"]
    assert theme["preview"]["revision"] == "1-1"


def test_thumbnail_updates_without_rebuilding_theme_cards(controller, qtbot) -> None:
    controller.initialize()
    with qtbot.assertNotEmitted(controller.themesChanged):
        controller._store_thumbnail("b", "old", "/tmp/old.jpg")
        assert controller.themeThumbnails == {}
        with qtbot.waitSignal(controller.themeThumbnailsChanged):
            controller._store_thumbnail("b", "1-1", "/tmp/fresh.jpg")
    assert controller.themeThumbnails == {"b": "file:///tmp/fresh.jpg"}
    assert controller.current["name"] == "b"


def test_overlay_qml_loads_with_the_real_controller(controller) -> None:
    """The QML tree must compile; a broken binding is a silent failure."""
    from PySide6.QtCore import QUrl
    from PySide6.QtGui import QGuiApplication
    from PySide6.QtQml import QQmlApplicationEngine

    app = QGuiApplication.instance() or QGuiApplication([])
    engine = QQmlApplicationEngine()
    engine.addImportPath("/usr/lib/qt6/qml")
    engine.rootContext().setContextProperty("quickSwitch", controller)
    controller.initialize()

    path = PROJECT_ROOT / "qml" / "quick-switch" / "QuickSwitchContent.qml"
    component_path = QUrl.fromLocalFile(str(path))
    engine.load(component_path)
    assert engine.rootObjects(), "QuickSwitchContent.qml failed to load"
    assert app is not None


def test_search_enter_applies_visible_card_and_refuses_no_results(
    controller, monkeypatch, qtbot
) -> None:
    from PySide6.QtCore import Qt, QUrl
    from PySide6.QtQml import QQmlApplicationEngine, QQmlComponent
    from PySide6.QtTest import QTest
    import PySide6.QtQuick  # noqa: F401

    engine = QQmlApplicationEngine()
    engine.addImportPath("/usr/lib/qt6/qml")
    engine.rootContext().setContextProperty("quickSwitch", controller)
    component = QQmlComponent(
        engine, QUrl.fromLocalFile(str(PROJECT_ROOT / "qml" / "quick-switch" / "HostSurface.qml"))
    )
    window = component.createWithInitialProperties({"primary": True})
    assert window is not None
    controller.initialize()
    controller._settings["apply_animation"] = False
    applied = []
    monkeypatch.setattr(controller, "_start_apply", applied.append)
    qtbot.waitUntil(window.isVisible)

    QTest.keyClick(window, Qt.Key_Z)
    QTest.keyClick(window, Qt.Key_Return)
    assert applied == []
    QTest.keyClick(window, Qt.Key_Backspace)
    QTest.keyClick(window, Qt.Key_C)
    assert controller.current["name"] == "c"
    QTest.keyClick(window, Qt.Key_Left)
    QTest.keyClick(window, Qt.Key_Return)
    assert applied == ["c"]


def test_overlay_runs_the_closing_animation_and_reaches_apply(monkeypatch, tmp_path) -> None:
    """The whole Enter path: closing animation → transaction → reveal.

    Guards the QML id trap (`root.closeAnimation` is undefined, so the
    animation never starts and the overlay just sits there).
    """
    from PySide6.QtCore import QTimer, QUrl
    from PySide6.QtGui import QGuiApplication
    from PySide6.QtQml import QQmlApplicationEngine, QQmlComponent

    def fake_request(method, **_kwargs):
        if method == "quick_switch.get":
            return dict(SETTINGS)
        if method == "quick_switch.cards":
            return dict(CARDS)
        raise AssertionError(f"unexpected core call: {method}")

    stub = tmp_path / "kolira"
    stub.write_text(
        "#!/bin/sh\n"
        'case "$1 $2" in\n'
        '  "core quick_switch.apply") cat >/dev/null; '
        f"echo '{APPLIED}' ;;\n"
        '  "core operation.list") echo \'{"api":1,"ok":true,"data":{"busy":true,'
        '"operations":[{"profile":"b","state":"applying"}]}}\' ;;\n'
        "  *) exit 1 ;;\n"
        "esac\n"
    )
    stub.chmod(0o755)

    monkeypatch.setattr(qs, "core_request", fake_request)
    monkeypatch.setattr(qs, "resolve_cli_bin", lambda *args, **kwargs: str(stub))
    monkeypatch.setenv("KTM_THEME_PROFILE_BIN", str(stub))

    app = QGuiApplication.instance() or QGuiApplication([])
    engine = QQmlApplicationEngine()
    engine.addImportPath("/usr/lib/qt6/qml")
    controller = qs.QuickSwitchController()
    engine.rootContext().setContextProperty("quickSwitch", controller)
    component = QQmlComponent(
        engine,
        QUrl.fromLocalFile(
            str(PROJECT_ROOT / "qml" / "quick-switch" / "HostSurface.qml")
        ),
    )
    surface = component.createWithInitialProperties(
        {"screenIndex": 0, "primary": True, "interactive": True}
    )
    assert surface is not None

    controller.initialize()
    seen: list[str] = []
    controller.phaseChanged.connect(lambda: seen.append(controller.phase))

    QTimer.singleShot(800, controller.confirm)
    QTimer.singleShot(6000, app.quit)
    app.exec()

    assert "closing" in seen, f"the closing animation never ran: {seen}"
    assert "applying" in seen, f"the transaction never started: {seen}"
    assert "revealing" in seen, f"the reveal never started: {seen}"


def test_apply_screen_shader_is_shipped() -> None:
    """Qt 6 needs a precompiled shader; the source alone is not enough."""
    shaders = PROJECT_ROOT / "qml" / "quick-switch" / "shaders"
    assert (shaders / "apply.frag").is_file()
    assert (shaders / "apply.qsb").is_file()
    assert (shaders / "apply.qsb").stat().st_size > 0


def test_appearance_is_busy_reflects_the_core_probe(monkeypatch) -> None:
    monkeypatch.setattr(qs, "core_request", lambda method, **_kw: {"busy": True})
    assert qs.appearance_is_busy() is True
    monkeypatch.setattr(qs, "core_request", lambda method, **_kw: {"busy": False})
    assert qs.appearance_is_busy() is False


def test_appearance_is_busy_fails_open_when_the_core_is_unreachable(monkeypatch) -> None:
    def boom(method, **_kwargs):
        raise RuntimeError("core is gone")

    monkeypatch.setattr(qs, "core_request", boom)
    # A broken probe must never stop the overlay from opening.
    assert qs.appearance_is_busy() is False
