"""Quick Switch controller for browsing and applying themes and wallpapers.

The overlay is its own process. Everything that changes the desktop goes
through the Rust core, exactly like the main GUI: `quick_switch.cards` for the
carousel, `quick_switch.apply` for checking and applying the confirmed theme,
and `operation.list` for the real stages.

There is no progress channel in the core. The stage scale is built from the
durable operation record, and the moving bar inside a stage is honest about
being an animation, not a measurement.
"""

from __future__ import annotations

import json
import sys
import threading
from datetime import datetime
from typing import Optional

from PySide6.QtCore import (
    Property,
    QCoreApplication,
    QObject,
    QProcess,
    QTimer,
    QUrl,
    Signal,
    Slot,
)

from core.cli_core import core_cli_process, core_request, resolve_cli_bin
from core.wallpaper_presentation import wallpaper_model_urls

# ── phases ────────────────────────────────────────────────────────────────────
LOADING = "loading"
SELECT = "select"
CLOSING = "closing"
APPLYING = "applying"
REVEALING = "revealing"
ATTENTION = "attention"
ERROR = "error"
SLOW_APPLY_MS = 45_000

# The record states the core actually writes, in the order they happen.
STAGE_BY_STATE = {
    "preparing": 0,
    "applying": 1,
    "recovering": 1,
}


def appearance_is_busy() -> bool:
    """True when another process is applying a theme right now.

    Wallpaper Quick Switch uses this probe before opening. The theme
    carousel can open while the core is busy and checks on confirmation.
    The probe fails open (returns False) when the core cannot be reached — a
    broken check must never stop the overlay from opening.
    """
    try:
        data = core_request("operation.busy") or {}
    except (RuntimeError, ValueError):
        return False
    return bool(data.get("busy"))


class QuickSwitchController(QObject):
    """State machine behind the overlay."""

    themesChanged = Signal()
    indexChanged = Signal()
    phaseChanged = Signal()
    stageChanged = Signal()
    statusChanged = Signal()
    motionChanged = Signal()
    closed = Signal()
    overlayVisibilityChanged = Signal(bool)
    modeChanged = Signal()
    wallpaperTypesChanged = Signal()
    wallpaperScopeChanged = Signal()
    wallpaperPostersChanged = Signal()
    themeThumbnailsChanged = Signal()
    _thumbnailReady = Signal(str, str, str)

    def __init__(self, parent: Optional[QObject] = None, preview_only: bool = False, wallpaper_mode: bool = False) -> None:
        super().__init__(parent)
        self._themes: list[dict] = []
        self._index = 0
        self._phase = LOADING
        self._stage = 0
        self._status = ""
        self._message = ""
        self._attention: list[str] = []
        self._active_name = ""
        self._settings: dict = {}
        # Use reduced motion until KDE answers so an early Enter can proceed.
        self._system_reduced_motion = True
        self._motion_probe = None
        self._motion_checked = False
        self._theme_thumbnails: dict[str, str] = {}
        self._thumbnailReady.connect(self._store_thumbnail)
        self._apply_process: Optional[QProcess] = None
        self._apply_hidden = False
        self._apply_animated = False
        self._slow_apply = QTimer(self)
        self._slow_apply.setInterval(SLOW_APPLY_MS)
        self._slow_apply.setSingleShot(True)
        self._slow_apply.timeout.connect(self._show_slow_apply)
        self._poll = QTimer(self)
        self._poll.setInterval(700)
        self._poll.timeout.connect(self._poll_operation)
        self._operation_query = core_cli_process(self, "operation.list", {"limit": 1})
        self._operation_query.finished.connect(self._read_operation)
        self._preview_only = preview_only
        self._wallpaper_mode = wallpaper_mode
        self._wallpaper_type = ""
        self._wallpaper_scope = "theme"
        self._wallpaper_posters: dict = {}
        self._wallpaper_data: dict = {}
        self._visible_signature: Optional[tuple] = None
        self._wallpaper_feed = None
        self._prefetched_wallpaper_theme = None
        self._wallpaper_job = None
        self._wallpaper_poll = QTimer(self)
        self._wallpaper_poll.setInterval(900)
        self._wallpaper_poll.timeout.connect(self._load_wallpapers)

    @Property(bool, notify=modeChanged)
    def wallpaperMode(self) -> bool:
        return self._wallpaper_mode

    @Property("QStringList", notify=wallpaperTypesChanged)
    def wallpaperTypes(self) -> list[str]:
        return list(dict.fromkeys(
            kind for provider in self._wallpaper_data.get("providers", []) for kind in provider["types"]
        ))

    @Property(str, notify=wallpaperTypesChanged)
    def wallpaperType(self) -> str:
        return self._wallpaper_type

    @Property(str, notify=wallpaperScopeChanged)
    def wallpaperScope(self) -> str:
        return self._wallpaper_scope

    @Property("QVariantMap", notify=wallpaperPostersChanged)
    def wallpaperPosters(self) -> dict:
        return self._wallpaper_posters

    @Property("QVariantMap", notify=themeThumbnailsChanged)
    def themeThumbnails(self) -> dict:
        return self._theme_thumbnails

    @Slot(str)
    def selectWallpaperScope(self, scope: str) -> None:
        if scope not in ("theme", "all") or scope == self._wallpaper_scope or self._phase != SELECT:
            return
        self._wallpaper_scope = scope
        self.wallpaperScopeChanged.emit()
        self._set_phase(LOADING)
        self._load_wallpapers()

    @Slot(str)
    def selectWallpaperType(self, kind: str) -> None:
        if kind in self.wallpaperTypes:
            self._wallpaper_type = kind
            self.wallpaperTypesChanged.emit()
            self._update_wallpaper_cards()

    @Slot()
    def nextWallpaperType(self) -> None:
        types = self.wallpaperTypes
        if self._wallpaper_type in types:
            self.selectWallpaperType(types[(types.index(self._wallpaper_type) + 1) % len(types)])

    # ── properties ────────────────────────────────────────────────────────────

    def _get_themes(self) -> list[dict]:
        return self._themes

    themes = Property("QVariantList", _get_themes, notify=themesChanged)

    def _get_index(self) -> int:
        return self._index

    index = Property(int, _get_index, notify=indexChanged)

    def _get_phase(self) -> str:
        return self._phase

    phase = Property(str, _get_phase, notify=phaseChanged)

    def _get_stage(self) -> int:
        return self._stage

    stage = Property(int, _get_stage, notify=stageChanged)

    def _get_status(self) -> str:
        return self._status

    status = Property(str, _get_status, notify=statusChanged)

    def _get_message(self) -> str:
        return self._message

    message = Property(str, _get_message, notify=statusChanged)

    def _get_attention(self) -> list[str]:
        return self._attention

    attention = Property("QVariantList", _get_attention, notify=statusChanged)

    def _get_current(self) -> dict:
        if 0 <= self._index < len(self._themes):
            return self._themes[self._index]
        return {}

    current = Property("QVariantMap", _get_current, notify=indexChanged)

    def _get_settings(self) -> dict:
        return self._settings

    settings = Property("QVariantMap", _get_settings, notify=themesChanged)

    def _get_preview_only(self) -> bool:
        return self._preview_only

    previewOnly = Property(bool, _get_preview_only, notify=themesChanged)

    def _get_busy(self) -> bool:
        return self._phase in (CLOSING, APPLYING, REVEALING)

    busy = Property(bool, _get_busy, notify=phaseChanged)

    def _get_reduced_motion(self) -> bool:
        """System setting unless the user overrode it in Quick Switch."""
        mode = str(self._settings.get("reduced_motion", "system"))
        if mode == "on":
            return True
        if mode == "off":
            return False
        return self._system_reduced_motion

    reducedMotion = Property(bool, _get_reduced_motion, notify=motionChanged)

    def _get_animate_apply(self) -> bool:
        return self._settings.get("apply_animation") is not False and not self._get_reduced_motion()

    animateApply = Property(bool, _get_animate_apply, notify=motionChanged)

    def _probe_system_motion(self) -> None:
        if self._settings.get("reduced_motion", "system") != "system" or self._motion_checked:
            return
        self._motion_checked = True
        process = QProcess(self)
        self._motion_probe = process
        process.setProgram("kreadconfig6")
        process.setArguments(["--file", "kdeglobals", "--group", "KDE", "--key", "AnimationDurationFactor"])
        timeout = QTimer(process)
        timeout.setSingleShot(True)
        timeout.timeout.connect(process.kill)

        def finish(code):
            timeout.stop()
            self._motion_probe = None
            try:
                reduced = code == 0 and float(bytes(process.readAllStandardOutput()).strip()) <= 0
            except ValueError:
                reduced = False
            process.deleteLater()
            if reduced != self._system_reduced_motion:
                self._system_reduced_motion = reduced
                self.motionChanged.emit()

        process.finished.connect(lambda code, _status: finish(code))
        process.errorOccurred.connect(lambda error: finish(1) if error == QProcess.FailedToStart else None)
        timeout.start(5000)
        process.start()

    @Slot()
    def stopMotionProbe(self) -> None:
        process = self._motion_probe
        if process is not None:
            process.kill()
            process.waitForFinished(100)

    # ── helpers ───────────────────────────────────────────────────────────────

    def _log(self, event: str, **fields: object) -> None:
        """One stderr line.

        The overlay usually starts from KDE's launcher, which puts its stderr
        in the journal: `journalctl --user | grep quick-switch`. Python must
        not write files itself (all file writes belong to the Rust core).
        """
        detail = " ".join(f"{key}={value}" for key, value in fields.items())
        print(
            f"{datetime.now():%Y-%m-%d %H:%M:%S} quick-switch {event} {detail}",
            file=sys.stderr,
            flush=True,
        )

    def _set_phase(self, phase: str) -> None:
        if phase != self._phase:
            self._phase = phase
            self.phaseChanged.emit()

    def _set_status(self, status: str) -> None:
        if status != self._status:
            self._status = status
            self.statusChanged.emit()

    def _set_stage(self, stage: int) -> None:
        if stage != self._stage:
            self._stage = stage
            self.stageChanged.emit()

    def _name_at(self, index: int) -> str:
        if 0 <= index < len(self._themes):
            return self._themes[index].get("name", "")
        return ""

    # ── data ──────────────────────────────────────────────────────────────────

    @Slot()
    def initialize(self) -> None:
        """Read settings and the card feed; called once the window is up."""
        try:
            self._settings = core_request("quick_switch.get") or {}
        except (RuntimeError, ValueError):
            self._settings = {}
        self.motionChanged.emit()
        self._probe_system_motion()
        if self._wallpaper_mode:
            self._set_phase(LOADING)
            self.themesChanged.emit()
            self._load_wallpapers()
            return
        try:
            data = core_request("quick_switch.cards") or {}
        except (RuntimeError, ValueError) as exc:
            self._fail(self.tr("Не удалось прочитать список тем: {error}").format(error=exc))
            return
        self._themes = list(data.get("themes") or [])
        self._theme_thumbnails = {}
        self.themeThumbnailsChanged.emit()
        self._active_name = data.get("active") or ""
        active = next(
            (
                position
                for position, theme in enumerate(self._themes)
                if theme.get("active")
            ),
            0,
        )
        self._index = min(active, max(len(self._themes) - 1, 0))
        self._status = ""
        self._message = ""
        self._attention = []
        self._stage = 0
        self._set_phase(SELECT)
        self.themesChanged.emit()
        self.indexChanged.emit()
        self._warm_thumbnails()

    def _load_wallpapers(self) -> None:
        if not self._wallpaper_mode or self._phase not in (LOADING, SELECT) or self._wallpaper_feed is not None:
            return
        scope = self._wallpaper_scope
        process = core_cli_process(self, "wallpaper.model", {"scope": scope})
        self._wallpaper_feed = process

        def finish(code):
            self._wallpaper_feed = None
            raw = bytes(process.readAllStandardOutput()).decode("utf-8", "replace")
            process.deleteLater()
            if not self._wallpaper_mode or self._phase not in (LOADING, SELECT):
                return
            if scope != self._wallpaper_scope:
                self._load_wallpapers()
                return
            try:
                reply = json.loads(raw)
                if code or not reply.get("ok"):
                    raise ValueError(reply.get("error") or self.tr("Could not read the wallpaper collection."))
                model = wallpaper_model_urls(reply["data"])
            except (ValueError, KeyError, TypeError) as exc:
                self._fail(str(exc))
                return
            if self._wallpaper_data != model:
                self._wallpaper_data = model
                if self._wallpaper_type not in self.wallpaperTypes:
                    items = model.get("items", [])
                    self._wallpaper_type = next(
                        (card["type"] for card in items if card.get("active") and not card.get("hidden")),
                        next((card["type"] for card in items if not card.get("hidden")),
                             next(iter(self.wallpaperTypes), "")),
                    )
                self.wallpaperTypesChanged.emit()
                self._update_wallpaper_cards()
            if self._phase == LOADING:
                self._set_phase(SELECT)
            if scope == "theme":
                self._prefetch_wallpapers(model.get("theme"))
            downloading = model.get("posters_pending") or any(
                (card.get("download") or {}).get("status") == "running"
                for card in model.get("items", [])
            )
            if downloading and not self._wallpaper_poll.isActive():
                self._wallpaper_poll.start()
            elif not downloading:
                self._wallpaper_poll.stop()

        process.finished.connect(lambda code, _status: finish(code))
        process.errorOccurred.connect(lambda error: finish(1) if error == QProcess.FailedToStart else None)
        process.start()

    def _prefetch_wallpapers(self, theme: Optional[str]) -> None:
        if not theme or theme == self._prefetched_wallpaper_theme:
            return
        self._prefetched_wallpaper_theme = theme
        process = core_cli_process(self, "wallpaper.prefetch", {"theme": theme})

        def finish(code):
            raw = bytes(process.readAllStandardOutput())
            process.deleteLater()
            if code or self._wallpaper_scope != "theme":
                return
            try:
                result = json.loads(raw).get("data") or {}
            except (ValueError, AttributeError):
                return
            if isinstance(result, dict) and (result.get("started") or result.get("running")):
                self._load_wallpapers()

        process.finished.connect(lambda code, _status: finish(code))
        process.errorOccurred.connect(lambda error: finish(1) if error == QProcess.FailedToStart else None)
        process.start()

    def _update_wallpaper_cards(self) -> None:
        selected = self._themes[self._index].get("id") if 0 <= self._index < len(self._themes) else None
        has_active_theme = self._wallpaper_data.get("theme") == self._wallpaper_data.get("active_theme")
        self._wallpaper_theme = self._wallpaper_data.get("active_theme", "")
        # Quick Switch shows only what can be applied right now: the media is
        # available locally and a provider is installed. Not-downloaded or
        # provider-less items stay in the full GUI only.
        cards = [
            {**card, "name": card["title"]}
            for card in self._wallpaper_data.get("items", [])
            if (has_active_theme or self._wallpaper_scope == "all")
            and card["type"] == self._wallpaper_type
            and not card.get("hidden")
            and card.get("local_path")
            and card.get("provider_available")
        ]
        posters = {card["id"]: card.get("poster", "") for card in cards}
        if posters != self._wallpaper_posters:
            self._wallpaper_posters = posters
            self.wallpaperPostersChanged.emit()
        signature = tuple(card["id"] for card in cards)
        new_index = next(
            (index for index, card in enumerate(cards) if card["id"] == selected),
            next((index for index, card in enumerate(cards) if card.get("active")), 0),
        )
        if signature == self._visible_signature and len(self._themes) == len(cards):
            # Same visible set (only progress/active fields changed): refresh the
            # existing card dicts in place and re-emit the current index. Reassigning
            # the list would replace the QML model, reset the carousel to the first
            # card and animate it back — the "wallpapers keep flipping" glitch.
            for existing, fresh in zip(self._themes, cards):
                existing.clear()
                existing.update(fresh)
            self._index = new_index
            self.indexChanged.emit()
            return
        self._visible_signature = signature
        self._themes = cards
        self._index = new_index
        self.themesChanged.emit()
        self.indexChanged.emit()

    def _wallpaper_transfer(self, method: str, item: str) -> None:
        if self._wallpaper_job is not None:
            return
        process = core_cli_process(self, method, {"theme": self._wallpaper_theme, "id": item})
        self._wallpaper_job = process

        def finish(code):
            self._wallpaper_job = None
            raw = bytes(process.readAllStandardOutput()).decode("utf-8", "replace")
            process.deleteLater()
            if not self._wallpaper_mode:
                return
            if code:
                try:
                    message = json.loads(raw).get("error")
                except ValueError:
                    message = None
                self._fail(message or self.tr("Wallpaper download action failed."))
            else:
                self._load_wallpapers()

        process.finished.connect(lambda code, _status: finish(code))
        process.errorOccurred.connect(lambda error: finish(1) if error == QProcess.FailedToStart else None)
        process.start()

    @Slot()
    def cancelWallpaperDownload(self) -> None:
        if not self._wallpaper_mode or self._preview_only:
            return
        job = self._get_current().get("download") or {}
        if job.get("status") == "running":
            self._wallpaper_transfer("wallpaper.cancel", job["id"])

    @Slot(int)
    def selectIndex(self, index: int) -> None:
        if self._phase != SELECT or index == self._index:
            return
        if not (0 <= index < len(self._themes)):
            return
        self._index = index
        self.indexChanged.emit()
        self._set_status("")

    @Slot(int)
    def step(self, delta: int) -> None:
        if not self._themes:
            return
        self.selectIndex((self._index + delta) % len(self._themes))

    def _warm_thumbnails(self) -> None:
        """Render and cache the small card wallpapers in the background.

        The first ever open pays for it; after that the overlay reads tiny
        JPEGs from `$XDG_CACHE_HOME/kolira/quick-switch/thumbs` and cards
        appear immediately.
        """
        pending = [
            (theme["name"], theme["preview"]["revision"])
            for theme in self._themes
            if theme.get("preview") and not theme.get("thumbPath")
        ]
        if not pending:
            return

        def work() -> None:
            for name, revision in pending:
                try:
                    thumb = core_request("quick_switch.thumbnail", name=name)
                except Exception:  # noqa: BLE001 - a background warm-up must never crash
                    continue
                path = (thumb or {}).get("path")
                if not path or thumb.get("revision") != revision:
                    continue
                try:
                    self._thumbnailReady.emit(name, revision, path)
                except RuntimeError:
                    return

        threading.Thread(target=work, daemon=True).start()

    @Slot(str, str, str)
    def _store_thumbnail(self, name: str, revision: str, path: str) -> None:
        if self._wallpaper_mode or not any(
            theme["name"] == name and (theme.get("preview") or {}).get("revision") == revision
            for theme in self._themes
        ):
            return
        self._theme_thumbnails[name] = QUrl.fromLocalFile(path).toString()
        self.themeThumbnailsChanged.emit()

    # ── flow ──────────────────────────────────────────────────────────────────

    @Slot()
    def confirm(self) -> None:
        """Apply a wallpaper directly or start the theme closing animation."""
        if self._phase != SELECT or self._preview_only:
            return
        name = self._name_at(self._index)
        if not name:
            return
        if self._wallpaper_mode:
            card = self._get_current()
            if not card.get("local_path"):
                if (card.get("source") or {}).get("kind") == "remote" and (card.get("download") or {}).get("status") != "running":
                    self._wallpaper_transfer("wallpaper.download", card["id"])
                return
            if not card.get("provider_available"):
                self._fail(self.tr(
                    "Video wallpapers need the Smart Video Wallpaper Reborn plugin — "
                    "install it from Kolira → Dependencies."
                ))
                return
            self._start_apply(card["id"])
            return
        self._set_status("")
        self._set_stage(0)
        if self._get_animate_apply():
            self._set_phase(CLOSING)
        else:
            self._start_apply(name)

    @Slot()
    def beginApply(self) -> None:
        """Start the selected theme once the closing animation has finished."""
        if self._phase != CLOSING:
            return
        name = self._name_at(self._index)
        if not name:
            self._fail(self.tr("Не выбрана тема"))
            return
        self._start_apply(name)

    @staticmethod
    def _blocking_lines(result: dict) -> list[str]:
        """What the overlay cannot decide or install for the user.

        `actions` (restart prompts) are deliberately not here: Quick Switch
        never restarts applications and does not ask about them (Q16).
        """
        lines: list[str] = []
        for item in result.get("missing") or []:
            lines.append(
                QCoreApplication.translate(
                    "QuickSwitchController", "Нет ресурса: {name} ({field})"
                ).format(
                    name=item.get("name", "?"), field=item.get("field", "?")
                )
            )
        for item in result.get("dependencies") or []:
            lines.append(
                QCoreApplication.translate(
                    "QuickSwitchController", "Зависимость: {name}"
                ).format(name=item.get("name", "?"))
            )
        return lines

    def _start_apply(self, name: str) -> None:
        self._apply_animated = self._get_animate_apply()
        self._set_phase(APPLYING)
        self._log("apply.start", name=name)
        if self._wallpaper_mode:
            process = QProcess(self)
            process.setProgram(resolve_cli_bin())
            if self._wallpaper_scope == "all":
                process.setArguments(["wallpaper", "apply-library", name])
            else:
                process.setArguments(["wallpaper", "apply", self._wallpaper_theme, name])
        else:
            process = core_cli_process(self, "quick_switch.apply", {"name": name})
        process.finished.connect(
            lambda code, status: self._apply_finished(code, status, process)
        )
        process.errorOccurred.connect(self._apply_start_error)
        self._apply_process = process
        if self._wallpaper_mode:
            # Let the desktop provider draw the transition with every overlay
            # surface hidden. Keep the process alive to handle apply errors.
            self._hide_during_apply()
        else:
            self._set_stage(0)
            self._set_status("")
            self._slow_apply.start()
            self._poll.start()
        process.start()

    def _apply_start_error(self, error: QProcess.ProcessError) -> None:
        if error == QProcess.FailedToStart and self._apply_process is not None:
            process = self._apply_process
            self._finish_apply_process(process)
            self._fail(self.tr("Не удалось запустить kolira: {error}").format(error=process.errorString()))

    def _finish_apply_process(self, process: QProcess) -> None:
        self._slow_apply.stop()
        self._poll.stop()
        self._apply_process = None
        process.deleteLater()

    def _apply_finished(self, code: int, status: QProcess.ExitStatus, process: QProcess) -> None:
        self._finish_apply_process(process)
        raw = bytes(process.readAllStandardOutput()).decode("utf-8", "replace").strip()
        errors = bytes(process.readAllStandardError()).decode("utf-8", "replace").strip()
        self._log(
            "apply.finished",
            code=code,
            status=status.name,
            program=process.program(),
            error=errors[:400],
            stdout=raw[:400],
        )
        try:
            payload = json.loads(raw)
        except ValueError:
            payload = None
        if code != 0 or status == QProcess.CrashExit:
            detail = (payload or {}).get("error") if isinstance(payload, dict) else None
            self._fail(detail or errors or raw or self.tr("Применение не удалось"))
            return
        if not isinstance(payload, dict):
            self._fail(raw or self.tr("Ядро вернуло не JSON"))
            return
        if self._wallpaper_mode:
            self.closed.emit()
            return
        result = payload.get("data") or {}
        outcome = result.get("outcome")
        if outcome == "busy":
            self._set_status(self.tr("Другая смена оформления ещё идёт. Нажмите Enter, чтобы повторить."))
            self._set_phase(SELECT)
            return
        if outcome == "attention":
            self._attention = self._blocking_lines(result)
            self._set_status(self.tr("Тема требует внимания"))
            self._set_phase(ATTENTION)
            return
        if outcome != "applied":
            self._fail(payload.get("error") or self.tr("Применение не удалось"))
            return
        self._set_stage(2)
        self._set_status(self.tr("Готово"))
        if not self._apply_animated:
            self.closed.emit()
            return
        self._set_phase(REVEALING)
        if self._apply_hidden:
            self.closed.emit()

    def _poll_operation(self) -> None:
        """Real stage from the durable operation record."""
        if self._operation_query.state() == QProcess.NotRunning:
            self._operation_query.start()

    def _read_operation(self, code: int, status: QProcess.ExitStatus) -> None:
        raw = bytes(self._operation_query.readAllStandardOutput()).decode("utf-8", "replace")
        self._operation_query.readAllStandardError()
        if self._wallpaper_mode or self._phase != APPLYING or code != 0 or status != QProcess.NormalExit:
            return
        try:
            payload = json.loads(raw)
        except ValueError:
            return
        operations = (payload.get("data") or {}).get("operations") or []
        for record in operations:
            expected = self._name_at(self._index)
            if record.get("profile") != expected:
                continue
            state = record.get("state") or ""
            stage = STAGE_BY_STATE.get(state)
            if stage is not None:
                self._set_stage(stage)
            return

    def _fail(self, message: str) -> None:
        self._attention = []
        self._message = message
        self._set_phase(ERROR)
        if self._apply_hidden:
            self._apply_hidden = False
            self.overlayVisibilityChanged.emit(True)

    @Slot()
    def retry(self) -> None:
        """Back to the carousel after an error or a refused confirmation."""
        self._message = ""
        self._attention = []
        self._set_stage(0)
        self._set_status("")
        self._set_phase(SELECT)
        self._load_wallpapers()

    @Slot(bool)
    def requestMode(self, wallpaper_mode: bool) -> None:
        if wallpaper_mode == self._wallpaper_mode:
            self.requestToggle()
        elif self._phase not in (CLOSING, APPLYING, REVEALING):
            self._wallpaper_poll.stop()
            self._wallpaper_mode = wallpaper_mode
            self._wallpaper_scope = "theme"
            self._prefetched_wallpaper_theme = None
            self._wallpaper_posters = {}
            self._wallpaper_data = {}
            self._themes = []
            self._index = 0
            self.modeChanged.emit()
            self.wallpaperScopeChanged.emit()
            self.wallpaperPostersChanged.emit()
            self.wallpaperTypesChanged.emit()
            self.themesChanged.emit()
            self.initialize()

    @Slot()
    def requestToggle(self) -> None:
        """A second launch (the hotkey again) closes the open overlay."""
        if self._phase == APPLYING:
            # Never hide a running transaction behind a hotkey.
            self._log("toggle.ignored", phase=self._phase)
            return
        self.closed.emit()

    @Slot()
    def dismiss(self) -> None:
        """Close without touching the desktop."""
        if self._phase == APPLYING:
            if not self._slow_apply.isActive():
                self._hide_during_apply()
            return
        self.closed.emit()

    @Slot()
    def windowsClosed(self) -> None:
        if self._phase == APPLYING:
            self._hide_during_apply()
        else:
            self.closed.emit()

    def _hide_during_apply(self) -> None:
        if not self._apply_hidden:
            self._apply_hidden = True
            self.overlayVisibilityChanged.emit(False)

    def _show_slow_apply(self) -> None:
        self._set_status(self.tr("Тема ещё применяется. Esc скроет оверлей."))

    @Slot()
    def finishReveal(self) -> None:
        """QML calls this when the reveal animation has finished."""
        self.closed.emit()

    @Slot()
    def openInKolira(self) -> None:
        """Hand over to the main GUI for anything the overlay cannot do."""
        QProcess.startDetached(resolve_cli_bin("kolira-gui"))
        self.closed.emit()
