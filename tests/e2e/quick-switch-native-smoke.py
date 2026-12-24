"""Exercise the native overlay and the shared QML against a fake Rust CLI."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

FIXTURE_CORE = """\
import json
import os
from pathlib import Path
import sys
import time

scenario = os.environ["KOLIRA_TEST_SCENARIO"]
log = Path(os.environ["KOLIRA_TEST_LOG"])
command = sys.argv[1:]
args = json.load(sys.stdin) if command[0] == "core" else {}
with log.open("a") as stream:
    stream.write(json.dumps([command, args]) + "\\n")

if command == ["core", "quick_switch.get"]:
    data = {"animation_speed": "fast", "apply_animation": True, "reduced_motion": "off", "glow": False}
elif command == ["core", "quick_switch.cards"]:
    data = {"active": "glass", "themes": [
        {"name": "glass", "active": True},
        {"name": "everforest", "active": False},
    ]}
    if scenario == "thumbnail":
        data["themes"][1]["preview"] = {"path": "/tmp/cold.jpg", "revision": "1"}
elif command == ["core", "quick_switch.thumbnail"]:
    time.sleep(.2)
    data = {"path": "/tmp/warm.jpg", "revision": "1"}
elif command == ["core", "quick_switch.apply"]:
    attempts = log.read_text().count("quick_switch.apply")
    if attempts == 3:
        time.sleep(.95)
    data = {"outcome": "busy" if attempts == 1 else "attention" if attempts == 2 else "applied",
            "missing": [{"name": "Paper", "field": "icon_theme"}]}
elif command == ["core", "operation.busy"]:
    data = {"busy": scenario == "wallpapers_busy"}
elif command == ["core", "wallpaper.model"]:
    items = [{"id": kind, "title": kind.title(), "type": kind, "active": kind == "image",
              "provider_available": True, "local_path": "/tmp/test-preview." + ext}
             for kind, ext in [("image", "png"), ("video", "mp4")]]
    items.extend([
        {"id": "remote", "title": "Remote", "type": "image", "provider_available": True},
        {"id": "hidden", "type": "image", "provider_available": True, "hidden": True, "local_path": "/tmp/test.png"},
        {"id": "unavailable", "type": "video", "provider_available": False, "local_path": "/tmp/test.mp4"},
    ])
    if scenario == "downloads":
        requests = log.read_text()
        if "wallpaper.prefetch" in requests and "wallpaper.cancel" not in requests:
            items[0]["download"] = {"status": "running"}
    if scenario == "wallpapers" and args["scope"] == "all":
        if log.read_text().count('"scope": "all"') > 1:
            items[1]["poster_path"] = "/tmp/poster.jpg"
    data = {"active_theme": "glass", "theme": "glass",
            "providers": [{"types": ["image", "video"]}], "items": items,
            "posters_pending": scenario == "wallpapers" and "poster_path" not in items[1]}
elif command == ["core", "wallpaper.prefetch"]:
    data = {"started": ["image"] if scenario == "downloads" else []}
elif command == ["core", "wallpaper.cancel"]:
    data = {}
elif command == ["core", "operation.list"]:
    data = {"operations": [{"profile": "everforest", "state": "applying"}]}
elif command in (["wallpaper", "apply-library", "video"], ["wallpaper", "apply", "glass", "image"]):
    if scenario == "wallpapers_error" and log.read_text().count('"wallpaper", "apply"') == 1:
        print(json.dumps({"error": "Wallpaper failed"}))
        sys.exit(1)
    print(json.dumps({"kind": "live"}))
    sys.exit(0)
else:
    raise AssertionError(command)
print(json.dumps({"api": 1, "ok": True, "data": data}))
"""

SCENARIOS = {
    "themes": """
    if (quickSwitch.phase === "attention") {
        if (!quickSwitch.attention[0].includes("Paper")) Qt.exit(6)
        quickSwitch.retry()
        return
    }
    if (quickSwitch.phase !== "select" || quickSwitch.settings.animation_speed !== "fast")
        return
    content.searchText = "everforest"
    if (quickSwitch.current.name !== "everforest") Qt.exit(7)
    if (attempts === 1 && !quickSwitch.status.includes("Enter")) Qt.exit(8)
    attempts++
    content.handleKey({key: Qt.Key_Return})
    """,
    "wallpapers": """
    if (quickSwitch.phase !== "select") return
    if (quickSwitch.wallpaperScope === "theme") {
        quickSwitch.selectWallpaperScope("all")
        return
    }
    if (quickSwitch.wallpaperType !== "video") quickSwitch.nextWallpaperType()
    if (quickSwitch.current.id !== "video" || quickSwitch.themes.length !== 1) Qt.exit(9)
    if (!quickSwitch.wallpaperPosters.video) return
    quickSwitch.confirm()
    """,
    "wallpapers_error": """
    if (quickSwitch.phase === "error") {
        if (quickSwitch.message !== "Wallpaper failed" || visibility.join(",") !== "false,true")
            Qt.exit(11)
        quickSwitch.retry()
        return
    }
    if (quickSwitch.phase !== "select") return
    if (quickSwitch.themes.length !== 1 || quickSwitch.current.id !== "image") Qt.exit(12)
    attempts++
    quickSwitch.confirm()
    """,
    "wallpapers_empty_search": """
    if (quickSwitch.phase !== "select") return
    if (!quickSwitch.current.id || !content.selectionVisible) Qt.exit(17)
    content.searchText = "no-such-wallpaper"
    if (content.selectionVisible || content.current.id || content.findChildButtonVisible) Qt.exit(18)
    content.handleKey({key: Qt.Key_Return})
    content.searchText = ""
    if (!content.selectionVisible || !content.current.id) Qt.exit(19)
    quickSwitch.dismiss()
    """,
    "card_containment": """
    if (quickSwitch.phase !== "select") return
    if (testCard.inputContains(Qt.point(1, 1)) || !testCard.inputContains(Qt.point(37, 50)))
        Qt.exit(20)
    if (testCard.glowEnabled || testCard.borderGlow.visible) Qt.exit(21)
    quickSwitch.dismiss()
    """,
    "wallpapers_busy": "",
    "downloads": """
    if (quickSwitch.phase !== "select") return
    if (quickSwitch.current.download && quickSwitch.current.download.status === "running") {
        if (attempts === 0) {
            attempts++
            quickSwitch.cancelWallpaperDownload()
        }
    } else if (attempts === 1) {
        quickSwitch.dismiss()
    }
    """,
    "thumbnail": """
    if (quickSwitch.phase !== "select") return
    if (attempts === 0) {
        attempts++
        quickSwitch.step(1)
    }
    if (!quickSwitch.themeThumbnails.everforest) return
    if (quickSwitch.current.name !== "everforest") Qt.exit(13)
    quickSwitch.dismiss()
    """,
    "open_gui": """
    if (quickSwitch.phase === "select") quickSwitch.openInKolira()
    """,
    "preview": """
    if (quickSwitch.phase !== "select") return
    content.handleKey({key: Qt.Key_Return})
    if (quickSwitch.phase !== "select") Qt.exit(10)
    quickSwitch.dismiss()
    """,
}


def smoke(binary, app_dir, scenario):
    with tempfile.TemporaryDirectory(prefix="kolira-native-smoke-") as folder:
        root = Path(folder)
        qml = root / "qml/quick-switch"
        shutil.copytree(app_dir / "qml/quick-switch", qml)
        host = qml / "HostSurface.qml"
        source = host.read_text().replace("    QuickSwitchContent {", "    QuickSwitchContent {\n        id: content")
        content = qml / "QuickSwitchContent.qml"
        content.write_text(content.read_text().replace(
            '    property bool primary:', '    property bool findChildButtonVisible: applyWallpaperButton.visible\n    property bool primary:', 1
        ).replace('        Button {\n            anchors.horizontalCenter: parent.horizontalCenter\n            visible: quickSwitch.wallpaperMode',
                  '        Button {\n            id: applyWallpaperButton\n            anchors.horizontalCenter: parent.horizontalCenter\n            visible: quickSwitch.wallpaperMode', 1))
        card = qml / "ThemeCard.qml"
        card.write_text(card.read_text().replace('    id: card', '''    id: card
    property alias borderGlow: testGlow
    function inputContains(point) { return testInput.contains(point) }''', 1).replace('    Shape {', '    Shape {\n        id: testGlow', 1)
            .replace('    MouseArea {', '    MouseArea {\n        id: testInput', 1))
        host.write_text(source[:source.rfind("}")] + """
    ThemeCard {
        id: testCard
        visible: hostScenario === "card_containment"
        cardHeight: 100
        shape: "parallelogram"
        active: true
        glowEnabled: quickSwitch.settings.glow !== false
    }
    property int attempts: 0
    property var visibility: []
    property bool sawApplyStage: false
    Connections {
        target: quickSwitch
        function onOverlayVisibilityChanged(visible) { visibility.push(visible) }
        function onStageChanged() {
            if (quickSwitch.stage === 1) sawApplyStage = true
        }
        function onClosed() {
            if (hostScenario === "themes" && !sawApplyStage) Qt.exit(14)
            if (hostScenario === "wallpapers" && visibility.join(",") !== "false") Qt.exit(15)
            if (hostScenario === "wallpapers_error" && visibility.join(",") !== "false,true,false") Qt.exit(16)
        }
    }
    Timer { interval: 60; repeat: true; running: true; onTriggered: {
    """ + SCENARIOS[scenario] + """
    } }
    property string hostScenario: """ + json.dumps(scenario) + """
}
""")
        stub = root / "kolira"
        stub.write_text(f"#!{sys.executable}\n" + FIXTURE_CORE)
        stub.chmod(0o755)
        log = root / "requests"
        marker = root / "opened"
        gui = root / "kolira-gui"
        gui.write_text('#!/bin/sh\ntouch "$KOLIRA_TEST_OPENED"\n')
        gui.chmod(0o755)
        notify = root / "notify-send"
        notify.write_text('#!/bin/sh\nexit 0\n')
        notify.chmod(0o755)
        environment = {
            **os.environ,
            "HOME": folder,
            "XDG_CONFIG_HOME": str(root / "config"),
            "XDG_DATA_HOME": str(root / "data"),
            "XDG_CACHE_HOME": str(root / "cache"),
            "XDG_RUNTIME_DIR": folder,
            "TMPDIR": folder,
            "QT_QPA_PLATFORM": "offscreen",
            "KTM_THEME_PROFILE_BIN": str(stub),
            "KOLIRA_TEST_LOG": str(log),
            "KOLIRA_TEST_SCENARIO": scenario,
            "KOLIRA_TEST_OPENED": str(marker),
            "PATH": f"{root}:{os.environ['PATH']}",
        }
        flags = []
        if scenario.startswith("wallpapers") or scenario == "downloads":
            flags.append("--wallpapers")
        if scenario == "preview":
            flags.append("--preview")
        result = subprocess.run(
            [binary, "--app-dir", folder, *flags],
            capture_output=True, text=True, env=environment, timeout=10,
        )
        assert result.returncode == 0, (scenario, result.returncode, result.stderr)
        assert "ReferenceError:" not in result.stderr and "TypeError:" not in result.stderr, result.stderr
        calls = [json.loads(line) for line in log.read_text().splitlines()]
        mutations = [(command, args) for command, args in calls
                     if command[0] == "wallpaper" or command[1] in ("quick_switch.apply", "wallpaper.cancel")]
        expected = {
            "themes": [(["core", "quick_switch.apply"], {"name": "everforest"})] * 3,
            "wallpapers": [(["wallpaper", "apply-library", "video"], {})],
            "wallpapers_error": [(["wallpaper", "apply", "glass", "image"], {})] * 2,
            "downloads": [(["core", "wallpaper.cancel"], {"theme": "glass", "id": "image"})],
        }
        assert mutations == expected.get(scenario, []), (scenario, calls)
        if scenario == "wallpapers_busy":
            assert all(command[1] != "wallpaper.model" for command, _ in calls), calls
        if scenario == "open_gui":
            timeout = time.monotonic() + 2
            while not marker.exists() and time.monotonic() < timeout:
                time.sleep(.02)
            assert marker.is_file()
        print(f"PASS {scenario}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    args = parser.parse_args()
    for scenario in SCENARIOS:
        smoke(args.binary, Path(__file__).resolve().parents[2] / "gui/qt-app", scenario)
