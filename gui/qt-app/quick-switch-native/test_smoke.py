"""Exercise the native overlay and the shared QML against a fake Rust CLI."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

FIXTURE_CORE = """\
import json
import os
from pathlib import Path
import sys

log = Path(os.environ["KOLIRA_TEST_LOG"])
command = sys.argv[1:]
args = json.load(sys.stdin) if command[0] == "core" else {}
with log.open("a") as stream:
    stream.write(json.dumps([command, args]) + "\\n")

if command == ["core", "quick_switch.get"]:
    data = {"animation_speed": "fast", "apply_animation": True, "reduced_motion": "off"}
elif command == ["core", "quick_switch.cards"]:
    data = {"active": "glass", "themes": [
        {"name": "glass", "active": True},
        {"name": "everforest", "active": False},
    ]}
elif command == ["core", "quick_switch.apply"]:
    attempts = log.read_text().count("quick_switch.apply")
    data = {"outcome": "busy" if attempts == 1 else "attention" if attempts == 2 else "applied",
            "missing": [{"name": "Paper", "field": "icon_theme"}]}
elif command == ["core", "wallpaper.model"]:
    items = [{"id": kind, "title": kind.title(), "type": kind, "active": kind == "image",
              "provider_available": True, "local_path": "/tmp/test-preview." + ext}
             for kind, ext in [("image", "png"), ("video", "mp4")]]
    data = {"active_theme": "glass", "theme": "glass",
            "providers": [{"types": ["image", "video"]}], "items": items}
elif command == ["core", "wallpaper.prefetch"]:
    data = {"started": []}
elif command == ["core", "operation.list"]:
    data = {"operations": []}
elif command == ["wallpaper", "apply-library", "video"]:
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
    quickSwitch.nextWallpaperType()
    if (quickSwitch.current.id !== "video") Qt.exit(9)
    quickSwitch.confirm()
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
        host.write_text(source[:source.rfind("}")] + """
    property int attempts: 0
    Timer { interval: 60; repeat: true; running: true; onTriggered: {
    """ + SCENARIOS[scenario] + """
    } }
}
""")
        stub = root / "kolira"
        stub.write_text(f"#!{sys.executable}\n" + FIXTURE_CORE)
        stub.chmod(0o755)
        log = root / "requests"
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
        }
        flags = {"themes": [], "wallpapers": ["--wallpapers"], "preview": ["--preview"]}
        result = subprocess.run(
            [binary, "--app-dir", folder, *flags[scenario]],
            capture_output=True, text=True, env=environment, timeout=10,
        )
        assert result.returncode == 0, (scenario, result.returncode, result.stderr)
        assert "ReferenceError:" not in result.stderr and "TypeError:" not in result.stderr, result.stderr
        calls = [json.loads(line) for line in log.read_text().splitlines()]
        mutations = [(command, args) for command, args in calls
                     if command[0] == "wallpaper" or command[1] == "quick_switch.apply"]
        expected = {
            "themes": [(["core", "quick_switch.apply"], {"name": "everforest"})] * 3,
            "wallpapers": [(["wallpaper", "apply-library", "video"], {})],
            "preview": [],
        }
        assert mutations == expected[scenario], (scenario, calls)
        print(f"PASS {scenario}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    args = parser.parse_args()
    for scenario in SCENARIOS:
        smoke(args.binary, Path(__file__).resolve().parent.parent, scenario)
