"""Exercise selection changes and download failures through the GUI controller."""
import sys
from pathlib import Path
from threading import Event
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

import controllers
from controllers import WallpaperController
from core.protocol import CoreFactory


def make_controller(monkeypatch, handler):
    core = SimpleNamespace(list_wallpapers=lambda: [], current=lambda: "")
    monkeypatch.setattr(CoreFactory, "_wallpaper_core", core)
    monkeypatch.setattr(controllers, "core_request", handler)
    return WallpaperController()


def test_catalog_commands_wait_for_selected_collection_and_reject_stale_dialog(qtbot, monkeypatch):
    entered = Event()
    release = Event()
    calls = []

    def request(method, *, theme, **args):
        calls.append((method, theme, args))
        if method == "wallpaper.model":
            if theme == "B":
                entered.set()
                assert release.wait(5)
            return {"theme": theme}
        return {}

    ctrl = make_controller(monkeypatch, request)
    ctrl.openCatalog("A")
    qtbot.waitUntil(lambda: ctrl.catalogReady)
    original_selection = ctrl.catalogSelection
    ctrl.openCatalog("B")
    try:
        qtbot.waitUntil(entered.is_set)
        assert ctrl.catalog["theme"] == "A"
        assert not ctrl.catalogReady
        ctrl.catalogAction("hide", {"id": "old", "hidden": True})
        assert not any(method == "wallpaper.catalog.hide" for method, _, _ in calls)
    finally:
        release.set()
    qtbot.waitUntil(lambda: ctrl.catalogReady)
    assert ctrl.catalog["theme"] == "B"

    ctrl.catalogAction("add", {"type": "image"}, original_selection)
    assert not any(method == "wallpaper.catalog.add" for method, _, _ in calls)
    ctrl.catalogAction("hide", {"id": "new", "hidden": True})
    qtbot.waitUntil(lambda: not ctrl.busy)
    assert ("wallpaper.catalog.hide", "B", {"id": "new", "hidden": True}) in calls


def test_first_a_result_is_discarded_after_a_b_a_switch(qtbot, monkeypatch):
    entered = Event()
    release = Event()
    reads = []

    def request(method, *, theme):
        if method != "wallpaper.model":
            return {}
        reads.append(theme)
        if len(reads) == 1:
            entered.set()
            assert release.wait(5)
        return {"theme": theme, "revision": len(reads)}

    ctrl = make_controller(monkeypatch, request)
    published = []
    ctrl.catalogChanged.connect(lambda: published.append(ctrl.catalog["revision"]))
    ctrl.openCatalog("A")
    try:
        qtbot.waitUntil(entered.is_set)
        ctrl.openCatalog("B")
        ctrl.openCatalog("A")
        assert not ctrl.catalogReady
    finally:
        release.set()
    qtbot.waitUntil(lambda: ctrl.catalogReady)
    assert reads == ["A", "A"]
    assert published == [2]


def test_failed_automatic_download_can_retry_the_saved_card(qtbot, monkeypatch):
    additions = []
    downloads = []
    outcomes = []

    def request(method, *, theme, **args):
        if method == "wallpaper.model":
            return {"theme": theme, "items": [{"id": item} for item in additions]}
        if method == "wallpaper.catalog.add":
            additions.append("saved-card")
            return {"id": additions[-1]}
        if method == "wallpaper.download":
            downloads.append((theme, args["id"]))
            if len(downloads) == 1:
                raise ValueError("Network is disabled")
        return {}

    ctrl = make_controller(monkeypatch, request)
    ctrl.operationFinished.connect(lambda *args: outcomes.append(args))
    ctrl.openCatalog("A")
    qtbot.waitUntil(lambda: ctrl.catalogReady)
    ctrl.catalogAction("add", {
        "type": "image", "title": "Test wallpaper",
        "source": {"kind": "remote", "url": "https://example.invalid/example.png"},
    }, ctrl.catalogSelection)
    qtbot.waitUntil(lambda: bool(ctrl.catalog.get("items")))
    assert outcomes[0][0]
    assert "Wallpaper was added" in outcomes[0][1]
    assert ctrl.catalogDownloadErrors["saved-card"]
    ctrl.catalogAction("download", {"id": "saved-card"})
    qtbot.waitUntil(lambda: not ctrl.busy)
    assert additions == ["saved-card"]
    assert downloads == [("A", "saved-card"), ("A", "saved-card")]
    assert not ctrl.catalogDownloadErrors


def test_auto_catalog_refresh_rejects_previous_dialog(qtbot, monkeypatch):
    active = "A"
    additions = []

    def request(method, **args):
        if method == "wallpaper.model":
            return {"theme": active}
        if method == "wallpaper.catalog.add":
            additions.append(args)
        return {}

    ctrl = make_controller(monkeypatch, request)
    ctrl.openCatalog("")
    qtbot.waitUntil(lambda: ctrl.catalogReady)
    original = ctrl.catalogSelection
    active = "B"
    ctrl.refreshCatalog()
    qtbot.waitUntil(lambda: ctrl.catalog["theme"] == "B")
    ctrl.catalogAction("add", {"source": {"kind": "remote"}}, original)
    qtbot.waitUntil(lambda: not ctrl.busy)
    assert ctrl.catalogSelection != original
    assert not additions


def test_background_download_clears_start_error(qtbot, monkeypatch):
    card = {"id": "image"}

    def request(method, **args):
        if method == "wallpaper.model":
            return {"theme": "A", "items": [dict(card)]}
        return {}

    ctrl = make_controller(monkeypatch, request)
    ctrl.openCatalog("A")
    qtbot.waitUntil(lambda: ctrl.catalogReady)
    for state in ({"download": {"status": "running"}}, {"local_path": "/tmp/a.png"}):
        ctrl._catalog_download_errors["A"] = {"image": "failed"}
        card = {"id": "image", **state}
        ctrl.refreshCatalog()
        qtbot.waitUntil(lambda: not ctrl.catalogDownloadErrors)
