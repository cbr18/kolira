#!/usr/bin/env bash
set -euo pipefail

say() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m==> %s\033[0m\n' "$*" >&2; }

KIT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RUST_DIR="$KIT_DIR/gui/qt-app/src/core/rust_core"
RELEASE_DIR="$RUST_DIR/target/release"
APP_SRC="$KIT_DIR/gui/qt-app"

BINDIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATADIR="${XDG_DATA_HOME:-$HOME/.local/share}"
CONFIGDIR="${XDG_CONFIG_HOME:-$HOME/.config}"
APPDIR="$DATADIR/kolira"
LEGACY_APPDIR="$DATADIR/kolira-manager"
APPSDIR="$DATADIR/applications"
ICONDIR="$DATADIR/icons/hicolor/scalable/apps"
MARKER=".installed-by-kolira"
BACKUP_ROOT="$CONFIGDIR/kolira/backups"
CLI_BACKUP_DIR="$BACKUP_ROOT/deploy-kolira-$(date +%Y%m%d-%H%M%S)-$$"
GUI_BACKUP_DIR="$BACKUP_ROOT/deploy-kolira-$(date +%Y%m%d-%H%M%S)"
[ -e "$CLI_BACKUP_DIR" ] && CLI_BACKUP_DIR="$CLI_BACKUP_DIR-$$"
[ -e "$GUI_BACKUP_DIR" ] && GUI_BACKUP_DIR="$GUI_BACKUP_DIR-$$"

MODE="all" # all | cli | gui
VENV_MODE="auto" # auto | yes | no
RESTART="no"     # yes: restart a running kolira after install
PREBUILT="no"
THEMES="yes"     # no: do not add the bundled themes (themes/)
ORIGINAL="yes"   # no: do not save the current look on the first install
WITH_DEPS="no"   # yes: install the bundled themes' dependencies after install
ORIGINAL_THEME="my-original-look"

usage() {
  cat <<'EOF'
Usage: install-kolira.sh [OPTIONS]

Install kolira: the Rust CLI (kolira, theme-menu,
wallpaper-picker, wallpaper-next, wallpaper-prev) and, by default, the Kolira
GUI (kolira-gui) with its launcher and desktop entry.

Options:
  --only-cli    Install only the Rust CLI, skip the Qt/QML application
  --only-gui    Install only the kolira GUI (the CLI must already
                be up to date for the app to work)
  --prebuilt    Install binaries from the release kit's bin/ directory
  --with-venv   Always build a venv inside the installed app
  --no-venv     Never build a venv — use the system PySide6
  --restart     Restart a running kolira so it picks up the new
                version (default: only warn that the old copy is running)
  --no-themes   Do not add or update the bundled themes from themes/ (by default
                new ones are added and ones the kit changed are replaced, unless
                you changed them; nothing is applied)
  --no-original-theme
                Do not save the current look as the theme "my-original-look"
                (by default done on the first install, when you have no themes yet)
  --with-deps   After install, install the dependencies of the bundled themes
                (AUR packages need an AUR helper — yay or paru — installed first)
  -h, --help    Show this help message and exit.

Binaries installed to ${XDG_BIN_HOME:-~/.local/bin}:
  kolira, theme-menu, wallpaper-picker, wallpaper-next, wallpaper-prev
(built with `cargo build --release` in gui/qt-app/src/core/rust_core)

GUI installed to:
  ${XDG_DATA_HOME:-~/.local/share}/kolira/
  ~/.local/bin/kolira-gui and ~/.local/bin/kolira-quick-switch
  ${XDG_DATA_HOME:-~/.local/share}/applications/kolira.desktop
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    -h | --help)
      usage
      exit 0
      ;;
    --only-cli)
      MODE="cli"
      ;;
    --only-gui)
      MODE="gui"
      ;;
    --no-gui)
      # Backwards-compatible alias for --only-cli (kept for old scripts).
      MODE="cli"
      ;;
    --quick-switch-cpp)
      # Accepted for callers upgrading from the experimental installer.
      ;;
    --prebuilt)
      PREBUILT="yes"
      ;;
    --with-venv)
      VENV_MODE="yes"
      ;;
    --no-venv)
      VENV_MODE="no"
      ;;
    --restart)
      RESTART="yes"
      ;;
    --no-themes)
      THEMES="no"
      ;;
    --no-original-theme)
      ORIGINAL="no"
      ;;
    --with-deps)
      WITH_DEPS="yes"
      ;;
    *)
      say "Unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
  shift
done

# Fail early with a clear message when a build prerequisite is missing, and warn
# about runtime tools that are optional but needed for the full experience.
check_prerequisites() {
  if [ "$PREBUILT" = "no" ] && [ "$MODE" != "cli" ] && ! command -v cmake >/dev/null 2>&1; then
    warn "Для сборки Quick Switch нужны CMake, компилятор C++17 и библиотеки Qt 6 для разработки."
    warn "Arch Linux: sudo pacman -S --needed base-devel cmake qt6-base qt6-declarative"
    exit 1
  fi
  if [ "$PREBUILT" = "no" ] && [ "$MODE" != "gui" ] && ! command -v cargo >/dev/null 2>&1; then
    warn "cargo (Rust) не найден — нужен для сборки CLI (kolira и др.)."
    warn "Установите: sudo pacman -S --needed rust  (или поставьте rustup)."
    exit 1
  fi
  if ! command -v python3 >/dev/null 2>&1; then
    if [ "$MODE" != "cli" ] || [ "$WITH_DEPS" = "yes" ]; then
      warn "python3 не найден — нужен для GUI и регистрации зависимостей."
      warn "Установите: sudo pacman -S --needed python."
      exit 1
    fi
    warn "python3 не найден (для --only-cli без --with-deps не требуется)."
  fi
  command -v wofi >/dev/null 2>&1 ||
    warn "wofi не найден — меню (theme-menu, wallpaper-picker) не будут работать: sudo pacman -S wofi"
  command -v magick >/dev/null 2>&1 ||
    warn "imagemagick не найден — миниатюры обоев не будут работать: sudo pacman -S imagemagick"
  if ! python3 -c 'import PySide6' >/dev/null 2>&1 &&
     ! command -v uv >/dev/null 2>&1 &&
     ! python3 -m pip --version >/dev/null 2>&1; then
    warn "PySide6 не найден и нет uv/pip для venv — GUI не запустится."
    warn "Установите: sudo pacman -S --needed pyside6  (или python-pip / uv)."
  fi
}
check_prerequisites

CLI_SCRIPTS=(
  "kolira"
  "theme-menu"
  "wallpaper-picker"
  "wallpaper-next"
  "wallpaper-prev"
)

# PIDs of kolira processes running from the installed copy: the
# launcher cd's into $APPDIR and execs `python -m src`.
running_gui_pids() {
  local proc pid cwd cmdline app_real
  app_real="$(readlink -f "$APPDIR" 2>/dev/null || printf '%s' "$APPDIR")"
  for proc in /proc/[0-9]*; do
    pid="${proc#/proc/}"
    [ "$pid" = "$$" ] && continue
    cwd="$(readlink "$proc/cwd" 2>/dev/null)" || continue
    [ "$cwd" = "$app_real" ] || continue
    cmdline="$(tr '\0' ' ' <"$proc/cmdline" 2>/dev/null)" || continue
    case "$cmdline" in
      *" -m src"*) printf '%s\n' "$pid" ;;
    esac
  done
}

# A running copy keeps executing the old code until it is restarted.
handle_running_gui() {
  local pids
  pids="$(running_gui_pids | tr '\n' ' ')"
  pids="${pids% }"
  [ -n "$pids" ] || return 0

  if [ "$RESTART" != "yes" ]; then
    warn "kolira запущен (PID $pids) и работает на старой версии."
    warn "Перезапустите приложение или запустите установщик с --restart."
    return 0
  fi

  say "Перезапуск kolira (PID $pids)"
  # shellcheck disable=SC2086 # word splitting of the PID list is intended
  kill -TERM $pids 2>/dev/null || true
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    [ -z "$(running_gui_pids)" ] && break
    sleep 0.5
  done
  if [ -n "$(running_gui_pids)" ]; then
    warn "Старая копия не завершилась — перезапустите её вручную."
    return 0
  fi
  if [ -z "${KTM_INSTALL_NO_LAUNCH:-}" ] && command -v setsid >/dev/null 2>&1; then
    setsid -f "$BINDIR/kolira-gui" >/dev/null 2>&1 </dev/null || true
    say "Запущена новая версия."
  else
    say "Старая копия завершена; запустите kolira."
  fi
}

check_cli_binaries() {
  local program
  for program in "${CLI_SCRIPTS[@]}"; do
    if [ ! -x "$RELEASE_DIR/$program" ]; then
      warn "Missing binary: $RELEASE_DIR/$program"
      exit 1
    fi
  done
}

install_cli() {
  say "Installing kolira CLI (Rust)"
  if [ "$PREBUILT" = "no" ]; then
    say "Building the Rust CLI (cargo build --release)"
    ( cd "$RUST_DIR" && cargo build --release --bins )
    check_cli_binaries
  fi
  mkdir -p "$BINDIR" "$CLI_BACKUP_DIR/bin"

  say "Backing up existing binaries..."
  for script in "${CLI_SCRIPTS[@]}"; do
    if [ -e "$BINDIR/$script" ]; then
      cp -a "$BINDIR/$script" "$CLI_BACKUP_DIR/bin/$script"
    fi
  done

  for script in "${CLI_SCRIPTS[@]}"; do
    say "Installing $script"
    install -m 0755 "$RELEASE_DIR/$script" "$BINDIR/$script"
  done

  printf '%s\n' '{}' | "$BINDIR/kolira" core agent.install
  say "Installed kolira CLI to $BINDIR"
  say "Backup: $CLI_BACKUP_DIR"
}

# First install: the current look as a theme to come back to. Only when there
# are no themes yet, so an update never overwrites it or saves another theme's
# look under this name. A failure must not stop the installation.
save_original_look() {
  [ "$ORIGINAL" = "yes" ] || return 0
  local cli="$BINDIR/kolira"
  [ -x "$cli" ] || return 0
  [ -z "$("$cli" list 2>/dev/null)" ] || return 0
  say "Сохраняю текущий вид как тему «$ORIGINAL_THEME» — к ней можно вернуться (отказаться: --no-original-theme)"
  if ! KTM_OFFLINE=1 "$cli" save "$ORIGINAL_THEME" --description="Как всё выглядело до установки kolira" >/dev/null; then
    warn "Не удалось сохранить текущий вид. Сделайте это сами перед сменой темы: kolira save $ORIGINAL_THEME"
  fi
}

# The ready themes shipped in themes/ (exports made with `export --public`):
# new ones are added, ones the kit changed are replaced unless the user changed
# them (`kolira bundled sync`). Never applied.
# What applying themes may do by itself (store downloads, system packages,
# restarting programs) is the user's choice: ask it once, on a terminal, if
# not answered yet (the GUI asks on its first start otherwise).
ask_automation() {
  local cli="$BINDIR/kolira"
  [ -x "$cli" ] || return 0
  [ -t 0 ] && [ -t 1 ] || return 0
  "$cli" automation --json 2>/dev/null | grep -q '"configured":false' || return 0
  say "Автоматизация тем"
  "$cli" automation ask || warn "Не сохранено — приложение спросит при первом запуске."
}

install_bundled_themes() {
  [ "$THEMES" = "yes" ] || return 0
  local cli="$BINDIR/kolira" line
  [ -x "$cli" ] || return 0
  [ -d "$KIT_DIR/themes" ] || return 0
  "$cli" bundled sync "$KIT_DIR/themes" 2>&1 | while IFS= read -r line; do say "$line"; done
  return 0
}

prepare_quick_switch() {
  quick_switch_build="$(mktemp -d)"
  trap 'rm -rf -- "$quick_switch_build"' EXIT
  say "Building Quick Switch (C++)"
  if ! cmake -S "$APP_SRC/quick-switch-native" -B "$quick_switch_build" -DCMAKE_BUILD_TYPE=Release ||
     ! cmake --build "$quick_switch_build" --parallel 4 ||
     [ ! -x "$quick_switch_build/kolira-quick-switch-native" ]; then
    warn "Не удалось собрать Quick Switch. Существующая установка сохранена."
    warn "Arch Linux: sudo pacman -S --needed base-devel cmake qt6-base qt6-declarative"
    exit 1
  fi
  quick_switch_binary="$quick_switch_build/kolira-quick-switch-native"
}

install_gui() {
  for required in "$APP_SRC/src/__main__.py" "$APP_SRC/kolira-manager.sh" \
    "$APP_SRC/resources/kolira.desktop" \
    "$APP_SRC/resources/kolira-quick-switch.desktop" \
    "$APP_SRC/resources/kolira-wallpaper-quick-switch.desktop" \
    "$APP_SRC/resources/icons/kolira-icon.svg"; do
    if [ ! -f "$required" ]; then
      warn "Missing source: $required"
      exit 1
    fi
  done

  backup() { # path label [prune-dev]
    [ -e "$1" ] || return 0
    mkdir -p "$(dirname "$GUI_BACKUP_DIR/$2")"
    rm -rf "${GUI_BACKUP_DIR:?}/$2"
    cp -a "$1" "$GUI_BACKUP_DIR/$2"

    if [ "${3:-}" = "prune-dev" ]; then
      local pruned=""
      for dev in ".venv" "src/core/rust_core/target"; do
        if [ -e "$GUI_BACKUP_DIR/$2/$dev" ]; then
          rm -rf "${GUI_BACKUP_DIR:?}/$2/$dev"
          pruned="$pruned $dev"
        fi
      done
      if [ -n "$pruned" ]; then
        say "Backup: $1 → $GUI_BACKUP_DIR/$2 (pruned:$pruned)"
        return 0
      fi
    fi

    say "Backup: $1 → $GUI_BACKUP_DIR/$2"
  }

  say "Installing kolira"
  mkdir -p "$BINDIR" "$APPSDIR" "$ICONDIR"

  backup "$APPDIR" "app" prune-dev
  backup "$LEGACY_APPDIR" "legacy-kolira-manager" prune-dev
  backup "${BINDIR}/kolira-gui" "bin/kolira-gui"
  backup "${BINDIR}/kolira-quick-switch" "bin/kolira-quick-switch"
  backup "$APPSDIR/kolira.desktop" "applications/kolira.desktop"
  backup "$APPSDIR/kolira-quick-switch.desktop" "applications/kolira-quick-switch.desktop"
  backup "$APPSDIR/kolira-wallpaper-quick-switch.desktop" "applications/kolira-wallpaper-quick-switch.desktop"

  say "Copying application → $APPDIR"
  mkdir -p "$APPDIR"
  if command -v rsync >/dev/null 2>&1; then
    rsync -a --delete \
      --exclude '.venv' --exclude '__pycache__' --exclude '*.egg-info' \
      --exclude 'target' --exclude 'tests' \
      --exclude '/quick-switch-native/kolira-quick-switch-native' \
      "$APP_SRC/" "$APPDIR/"
  else
    find "$APPDIR" -mindepth 1 -maxdepth 1 ! -name quick-switch-native -exec rm -rf {} +
    tar -C "$APP_SRC" \
      --exclude='.venv' --exclude='__pycache__' --exclude='*.egg-info' \
      --exclude='target' --exclude='tests' -cf - . |
      tar -C "$APPDIR" -xf -
  fi
  local native_dir="$APPDIR/quick-switch-native" staged_native
  mkdir -p "$native_dir"
  staged_native="$(mktemp "$native_dir/.kolira-quick-switch-native.XXXXXX")"
  install -m 755 "$quick_switch_binary" "$staged_native"
  mv -f -- "$staged_native" "$native_dir/kolira-quick-switch-native"
  install -m 644 "$KIT_DIR/mcp/kolira_profile_mcp.py" "$APPDIR/kolira_profile_mcp.py"
  install -m 644 "$KIT_DIR/VERSION" "$APPDIR/VERSION"
  printf '%s\n' "installed by $KIT_DIR/scripts/install-kolira.sh" > "$APPDIR/$MARKER"

  py_has_pyside() {
    command -v python3 >/dev/null 2>&1 &&
      python3 -c 'import PySide6' >/dev/null 2>&1
  }

  if [ "$VENV_MODE" = "no" ] || { [ "$VENV_MODE" = "auto" ] && py_has_pyside; }; then
    # rsync preserves .venv on updates. The launcher would still prefer it.
    rm -rf -- "${APPDIR:?}/.venv"
    if [ "$VENV_MODE" = "no" ]; then
      say "Venv skipped (--no-venv)"
      if ! py_has_pyside; then
        warn "Warning: the system Python cannot import PySide6 — install the distro package or run with --with-venv."
      fi
    else
      say "System PySide6 found ($(python3 -c 'import PySide6; print(PySide6.__version__)' 2>/dev/null)) — no venv needed"
    fi
  else
    say "Creating virtual environment in $APPDIR/.venv"
    if command -v uv >/dev/null 2>&1; then
      uv venv "$APPDIR/.venv"
      uv pip install --python "$APPDIR/.venv/bin/python" "PySide6>=6.7"
    else
      python3 -m venv "$APPDIR/.venv"
      "$APPDIR/.venv/bin/python" -m pip install --upgrade pip
      "$APPDIR/.venv/bin/python" -m pip install "PySide6>=6.7"
    fi
  fi

  say "Writing launcher → ${BINDIR}/kolira-gui"
  KIT_DIR_SED="${KIT_DIR//\\/\\\\}"
  KIT_DIR_SED="${KIT_DIR_SED//&/\\&}"
  KIT_DIR_SED="${KIT_DIR_SED//|/\\|}"

  write_launcher() { # path, program relative to the installed app
    local body staged_launcher
    body=$(cat <<'LAUNCHER'
#!/usr/bin/env bash
# kolira — launcher written by kolira.
set -euo pipefail

APP_DIR="${KDE_THEME_MANAGER_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/kolira}"
PROGRAM="$APP_DIR/@PROGRAM@"

if [ ! -x "$PROGRAM" ]; then
  printf 'kolira: not installed (%s not found)\n' "$PROGRAM" >&2
  printf 'Install it with: %s/scripts/install-kolira.sh\n' \
    "${THEME_PROFILE_KIT:-@KIT_DIR@}" >&2
  exit 127
fi

exec "$PROGRAM" "$@"
LAUNCHER
)
    body="${body//@KIT_DIR@/$KIT_DIR_SED}"
    body="${body//@PROGRAM@/$2}"
    staged_launcher="$(mktemp "$1.XXXXXX")"
    printf '%s\n' "$body" > "$staged_launcher"
    chmod 755 "$staged_launcher"
    mv -f -- "$staged_launcher" "$1"
  }

  write_launcher "${BINDIR}/kolira-gui" "kolira-manager.sh"
  write_launcher "${BINDIR}/kolira-quick-switch" "quick-switch-native/kolira-quick-switch-native"
  chmod 755 "$APPDIR/kolira-manager.sh"

  say "Installing desktop entries and icon"
  install -m 644 "$APP_SRC/resources/kolira.desktop" \
    "$APPSDIR/kolira.desktop"
  install -m 644 "$APP_SRC/resources/kolira-quick-switch.desktop" \
    "$APPSDIR/kolira-quick-switch.desktop"
  install -m 644 "$APP_SRC/resources/kolira-wallpaper-quick-switch.desktop" \
    "$APPSDIR/kolira-wallpaper-quick-switch.desktop"
  install -m 644 "$APP_SRC/resources/icons/kolira-icon.svg" \
    "$ICONDIR/kolira-icon.svg"
  rm -f "$ICONDIR/kolira.svg"

  if [ -e "$LEGACY_APPDIR" ]; then
    say "Removing obsolete copy $LEGACY_APPDIR (backed up above)"
    rm -rf "$LEGACY_APPDIR"
  fi

  if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$APPSDIR" 2>/dev/null || true
  fi
  if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$DATADIR/icons/hicolor" >/dev/null 2>&1 || true
  fi
  for ksycoca in kbuildsycoca6 kbuildsycoca5; do
    if command -v "$ksycoca" >/dev/null 2>&1; then
      "$ksycoca" >/dev/null 2>&1 || true
    fi
  done

  say "Done."
  say "Данные профилей остались в $CONFIGDIR/kolira/"
  if [ -d "$GUI_BACKUP_DIR" ]; then
    say "Бэкап заменённых GUI-файлов: $GUI_BACKUP_DIR"
  fi
  handle_running_gui
}

# Rust registers the selected interpreter and the first Quick Switch shortcut.
register_gui() {
  local cli="$BINDIR/kolira" runtime_python
  [ -x "$cli" ] || return 0
  runtime_python="$(command -v python3)"
  if [ -x "$APPDIR/.venv/bin/python" ]; then
    runtime_python="$APPDIR/.venv/bin/python"
  fi
  if ! "$cli" dependencies register-app "--python=$runtime_python" --json >/dev/null; then
    warn "Dependency registration failed; open Dependencies and check status after updating the CLI."
  fi
  if ! printf '%s\n' '{}' | "$cli" core quick_switch.install_shortcut >/dev/null; then
    warn "Quick Switch shortcut setup failed. Check the shortcut in Kolira Settings."
  fi
  if ! printf '%s\n' '{}' | "$cli" core quick_switch.install_wallpaper_shortcut >/dev/null; then
    warn "Wallpaper Quick Switch shortcut setup failed. Check the shortcut in Kolira Settings."
  fi
}

# Install every not-yet-installed dependency of the bundled themes through the
# Rust CLI (the single core). Package/AUR dependencies run in a terminal the
# user sees, where they type their own sudo password; AUR ones need yay/paru.
install_theme_dependencies() {
  local cli="$BINDIR/kolira"
  [ -x "$cli" ] || { warn "--with-deps: CLI не найден ($cli); пропускаю."; return 0; }
  local json
  if ! json="$("$cli" dependencies list 2>/dev/null)"; then
    warn "--with-deps: не удалось получить список зависимостей."
    return 0
  fi
  local helper aur_missing todo
  helper="$(command -v yay || command -v paru || true)"
  aur_missing="$(printf '%s' "$json" | python3 -c '
import json, sys
d = json.load(sys.stdin)
print(sum(1 for r in d if not r.get("installed") and r.get("can_install")
          and r["dependency"]["source"] == "aur"))
' 2>/dev/null || echo 0)"
  if [ "${aur_missing:-0}" -gt 0 ] && [ -z "$helper" ]; then
    warn "--with-deps: есть AUR-зависимости, но yay/paru не найден."
    warn "Установите AUR-helper (yay или paru) и повторите с --with-deps."
  fi
  todo="$(printf '%s' "$json" | python3 -c '
import json, sys
d = json.load(sys.stdin)
for r in d:
    if not r.get("installed") and r.get("can_install"):
        print(r["id"])
' 2>/dev/null || true)"
  if [ -z "$todo" ]; then
    say "Зависимости тем уже установлены."
    return 0
  fi
  say "Установка зависимостей тем (нужен интернет; для пакетов — sudo в терминале)…"
  # shellcheck disable=SC2086 # word splitting of the id list is intended
  if "$cli" dependencies install $todo; then
    say "Зависимости тем установлены."
  else
    warn "--with-deps: часть зависимостей не установилась."
    warn "Откройте «Зависимости» и повторите; AUR-пакеты требуют yay/paru."
  fi
}

if [ "$PREBUILT" = "yes" ]; then
  RELEASE_DIR="$KIT_DIR/bin"
  if [ "$MODE" != "gui" ]; then
    check_cli_binaries
    if ! "$RELEASE_DIR/kolira" --version >/dev/null; then
      warn "The packaged Kolira CLI cannot run on this system."
      exit 1
    fi
  fi
  if [ "$MODE" != "cli" ]; then
    quick_switch_binary="$RELEASE_DIR/kolira-quick-switch-native"
    if [ ! -x "$quick_switch_binary" ]; then
      warn "Missing binary: $quick_switch_binary"
      exit 1
    fi
    if ! QT_QPA_PLATFORM=offscreen "$quick_switch_binary" --help >/dev/null; then
      warn "The packaged Quick Switch cannot start. Check the installed Qt 6 runtime."
      exit 1
    fi
  fi
elif [ "$MODE" != "cli" ]; then
  prepare_quick_switch
fi

case "$MODE" in
  cli)
    install_cli
    save_original_look
    install_bundled_themes
    ask_automation
    say "Skipped the GUI (--only-cli)."
    ;;
  gui)
    install_gui
    register_gui
    say "Skipped the CLI (--only-gui)."
    ;;
  *)
    install_cli
    save_original_look
    install_bundled_themes
    ask_automation
    install_gui
    register_gui
    ;;
esac

if [ "$WITH_DEPS" = "yes" ]; then
  install_theme_dependencies
fi

if [ "$MODE" != "cli" ]; then
  say "Запуск: $(printf '%q' "$BINDIR/kolira-gui")  (или ярлык «kolira» в меню)"
fi
