#!/usr/bin/env bash
set -euo pipefail

KIT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
version="$(cat "$KIT_DIR/VERSION")"
tag="v$version"
name="kolira-$version-linux-$(uname -m)"

if [ "${1:-}" = "--help" ]; then
  printf 'Usage: %s [OUTPUT_DIRECTORY]\n' "$0"
  exit 0
fi
output="${1:-$KIT_DIR/tmp}"
mkdir -p "$output"
output="$(cd "$output" && pwd)"

git -C "$KIT_DIR" rev-parse --verify "$tag^{commit}" >/dev/null
if ! git -C "$KIT_DIR" diff --quiet "$tag" -- VERSION     gui/qt-app/src/core/rust_core gui/qt-app/quick-switch-native; then
  printf 'The binary sources must match %s.\n' "$tag" >&2
  exit 1
fi
for path in "$output/$name" "$output/$name.tar.gz" "$output/$name.tar.gz.sha256"; do
  if [ -e "$path" ] || [ -L "$path" ]; then
    printf 'Output already exists: %s\n' "$path" >&2
    exit 1
  fi
done

stage="$(mktemp -d "$output/.kolira-package.XXXXXX")"
trap 'rm -rf -- "$stage"' EXIT
package="$stage/$name"
mkdir -p "$package/bin" "$package/scripts"

rust="$KIT_DIR/gui/qt-app/src/core/rust_core"
cargo build --manifest-path "$rust/Cargo.toml" --locked --release --bins
cmake -S "$KIT_DIR/gui/qt-app/quick-switch-native" -B "$stage/native-build" -DCMAKE_BUILD_TYPE=Release
cmake --build "$stage/native-build" --parallel 4

git -C "$KIT_DIR" archive "$tag" VERSION LICENSE README.md README_RU.md docs themes \
  mcp/kolira_profile_mcp.py gui/qt-app/pyproject.toml gui/qt-app/kolira-manager.sh \
  gui/qt-app/qml gui/qt-app/resources gui/qt-app/i18n/kolira_ru.qm gui/qt-app/src |
  tar -xf - -C "$package" --exclude='gui/qt-app/src/core/rust_core'

for program in kolira theme-menu wallpaper-picker wallpaper-next wallpaper-prev; do
  install -m 755 "$rust/target/release/$program" "$package/bin/$program"
done
if [ "$("$package/bin/kolira" --version)" != "kolira $version" ]; then
  printf 'The compiled CLI version does not match %s.\n' "$version" >&2
  exit 1
fi
install -m 755 "$stage/native-build/kolira-quick-switch-native" \
  "$package/bin/kolira-quick-switch-native"
install -m 755 "$KIT_DIR/scripts/install-kolira.sh" "$KIT_DIR/scripts/uninstall-kolira.sh" \
  "$package/scripts/"
install -m 644 "$KIT_DIR/docs/BINARY_RELEASE.md" "$package/INSTALL.md"

cat > "$package/install.sh" <<'LAUNCHER'
#!/usr/bin/env bash
set -euo pipefail
kit="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$kit/scripts/install-kolira.sh" --prebuilt "$@"
LAUNCHER

cat > "$package/uninstall.sh" <<'LAUNCHER'
#!/usr/bin/env bash
set -euo pipefail
kit="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$kit/scripts/uninstall-kolira.sh" "$@"
LAUNCHER
chmod 755 "$package/install.sh" "$package/uninstall.sh"

tar -czf "$stage/$name.tar.gz" -C "$stage" "$name"
(cd "$stage" && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
mv -- "$package" "$stage/$name.tar.gz" "$stage/$name.tar.gz.sha256" "$output/"
printf 'Package: %s/%s.tar.gz\n' "$output" "$name"
