"""Install an extracted binary release in a temporary XDG tree."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def run(command, env, *, input_text=None, check=True):
    result = subprocess.run(command, env=env, text=True, capture_output=True,
                            input=input_text, timeout=120)
    if check and result.returncode:
        raise RuntimeError(f"{command!r} failed ({result.returncode})\n{result.stdout}\n{result.stderr}")
    return result


def file_hash(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def update_kit_theme(theme, description):
    """Create a new kit revision in the extracted test copy."""
    theme_file = theme / "theme.json"
    data = json.loads(theme_file.read_text())
    data["description"] = description
    theme_file.write_text(json.dumps(data))
    export_file = theme / "export.json"
    manifest = json.loads(export_file.read_text())
    manifest["files"]["theme.json"] = file_hash(theme_file)
    export_file.write_text(json.dumps(manifest))


def test_release(archive):
    with tempfile.TemporaryDirectory(prefix="kolira-binary-release-") as tmp:
        root = Path(tmp)
        extracted = root / "release with spaces"
        extracted.mkdir()
        shutil.unpack_archive(archive, extracted, "gztar")
        (kit,) = list(extracted.iterdir())
        version = (kit / "VERSION").read_text().strip()
        config = root / "config"
        data = root / "data"
        bindir = root / "bin"
        runtime = root / "runtime"
        config.mkdir()
        runtime.mkdir(mode=0o700)
        (config / "kdeglobals").write_text("[General]\nColorScheme=BreezeDark\n")
        layout = config / "plasma-org.kde.plasma.desktop-appletsrc"
        layout.write_text(
            "[Containments][1]\nlastScreen=0\nwallpaperplugin=org.kde.image\n"
            "[Containments][1][Wallpaper][org.kde.image][General]\n"
            "Image=file:///baseline.png\n"
        )
        config_root = config / "kolira"
        profiles = config_root / "themes"
        library = data / "wallpapers/Kolira"
        tripwire = root / "build tools"
        tripwire.mkdir()
        marker = root / "compiler was called"
        for tool in ("cargo", "rustc", "cmake", "c++", "g++"):
            executable = tripwire / tool
            executable.write_text('#!/bin/sh\ntouch "$KOLIRA_TEST_BUILD_MARKER"\nexit 69\n')
            executable.chmod(0o755)
        env = {
            **os.environ, "HOME": str(root), "XDG_CONFIG_HOME": str(config),
            "XDG_DATA_HOME": str(data), "XDG_CACHE_HOME": str(root / "cache"),
            "XDG_BIN_HOME": str(bindir), "XDG_RUNTIME_DIR": str(runtime), "TMPDIR": str(runtime),
            "PATH": f"{tripwire}:{bindir}:{os.environ['PATH']}", "QT_QPA_PLATFORM": "offscreen",
            "KTM_THEME_NO_APPLY": "1", "KTM_OFFLINE": "1", "KOLIRA_TEST_BUILD_MARKER": str(marker),
        }
        env.pop("KDE_THEME_MANAGER_DIR", None)
        env.pop("KTM_THEME_PROFILE_BIN", None)
        installer = kit / "install.sh"
        uninstaller = kit / "uninstall.sh"
        native = kit / "bin/kolira-quick-switch-native"
        unavailable = native.with_suffix(".missing")
        native.rename(unavailable)
        try:
            result = run([installer], env, check=False)
            assert result.returncode != 0 and "Missing binary" in result.stderr, result.stderr
            assert not bindir.exists() and not config_root.exists()
        finally:
            unavailable.rename(native)

        run([installer], env)
        cli = bindir / "kolira"
        assert run([cli, "--version"], env).stdout.strip() == f"kolira {version}"
        for file in (kit / "bin").iterdir():
            installed = (data / "kolira/quick-switch-native" if file == native else bindir) / file.name
            assert installed.is_file() and os.access(installed, os.X_OK)
            assert file_hash(installed) == file_hash(file), installed
        assert "Kolira Quick Switch (C++)" in run([bindir / "kolira-quick-switch", "--help"], env).stdout
        assert (data / "applications/kolira.desktop").exists()
        assert (data / "applications/kolira-quick-switch.desktop").exists()
        assert (data / "applications/kolira-wallpaper-quick-switch.desktop").exists()
        screenshot = root / "kolira-gui.png"
        gui = bindir / "kolira-gui"
        assert run([gui, "--version"], env).stdout.strip() == f"kolira {version}"
        run([gui], {**env, "KTM_SCREENSHOT": str(screenshot), "QT_QUICK_BACKEND": "software"})
        assert screenshot.is_file() and screenshot.stat().st_size > 1000
        bundles = sorted(path.name for path in (kit / "themes").iterdir() if (path / "export.json").exists())
        assert sorted(run([cli, "list"], env).stdout.splitlines()) == sorted([*bundles, "my-original-look"])
        original = profiles / "my-original-look/theme.json"
        saved_original = original.read_bytes()
        active = config_root / "active-profile"
        assert not active.exists() or active.read_text().strip() in ("", "my-original-look")
        assert "file:///baseline.png" in layout.read_text()
        assert (config / "kdeglobals").read_text() == "[General]\nColorScheme=BreezeDark\n"

        for theme in bundles:
            default = library / theme / "default"
            assert default.is_dir() and any(path.is_file() for path in default.iterdir()), theme
        run([cli, "apply", "glass", "--without-dependencies", "--json"], env)
        assert (config_root / "active-profile").read_text().strip() == "glass"
        request = json.dumps({"theme": "glass", "scope": "theme"})
        model = json.loads(run([cli, "core", "wallpaper.model"], env, input_text=request).stdout)["data"]
        available = [item for item in model["items"]
                     if item["type"] == "image" and item["local_path"] and not item["hidden"]]
        assert available, model
        item = next((item for item in available if item["id"] == model["default_id"]), available[0])
        run([cli, "wallpaper", "apply", "glass", item["id"]], env)
        current = json.loads(run([cli, "core", "wallpaper.current_state"], env, input_text="{}").stdout)
        assert current["ok"] and any(screen["path"] == item["local_path"] for screen in current["data"]), current
        print(f"PASS clean install, packaged executables and {len(bundles)} themes with default wallpapers", flush=True)

        run([cli, "describe", "glass", "--set=kept local description"], env)
        glass = profiles / "glass/theme.json"
        changed = glass.read_bytes()
        update_kit_theme(kit / "themes/glass", "updated Glass from the test kit")
        update_kit_theme(kit / "themes/everforest", "updated Everforest from the test kit")
        reinstall = run([installer], env)
        assert "Kept theme glass" in reinstall.stdout, reinstall.stdout
        assert "Updated theme: everforest" in reinstall.stdout, reinstall.stdout
        assert glass.read_bytes() == changed and original.read_bytes() == saved_original
        forest = json.loads((profiles / "everforest/theme.json").read_text())
        assert forest["description"] == "updated Everforest from the test kit", forest["description"]
        print("PASS upgrade updates an unchanged bundle and preserves a local edit and original look", flush=True)

        run([uninstaller, "--only-gui", "--force"], env)
        assert not (data / "kolira").exists() and not (bindir / "kolira-quick-switch").exists()
        assert cli.is_file() and glass.is_file() and library.is_dir()
        run([installer, "--only-gui"], env)
        assert (bindir / "kolira-quick-switch").is_file()
        run([uninstaller, "--force"], env)
        assert not cli.exists() and not (data / "kolira").exists()
        assert not (data / "applications/kolira-quick-switch.desktop").exists()
        assert not config_root.exists() and library.is_dir()
        assert not marker.exists(), "an installer invoked a build tool"
        print("PASS GUI-only uninstall/reinstall and full uninstall, no compiler invoked", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("archive", type=Path)
    test_release(parser.parse_args().archive)
