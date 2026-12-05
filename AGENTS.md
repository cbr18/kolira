# AGENTS.md — kolira

Instructions for AI agents and contributors working in this repository.

## What this repository is

`kolira` is the **source of truth** for:

| Area | Source |
|---|---|
| Rust CLI | `gui/qt-app/src/core/rust_core/src/bin/` (`kolira`, `theme-menu`, `wallpaper-*`) |
| Qt/QML GUI ("kolira") | `gui/qt-app/` |
| Install / update / uninstall | `scripts/*.sh` |
| Tests | `tests/test-scripts.sh`, `gui/qt-app/tests/` |

Deployed copies live in `~/.local/bin/`, `~/.local/share/kolira/`
and `~/.local/share/applications/`. **Never edit deployed copies directly** —
edit the kit and re-run the installer.

The end-user data directory (`~/.config/kolira/`: `themes/`, `backups/`, `manifests/`,
`active-profile`, `app-preferences.json`) is separate from the code and is never
replaced as a deployed code directory. Install/update registers dependencies through
Rust and synchronizes bundled themes according to the documented preservation rules.

## Architecture decision

**The production stack is «Rust core + Python GUI».**

The experimental branch adds a standalone C++ Quick Switch in
`gui/qt-app/quick-switch-native/`. It hosts the shared QML and uses the same
Rust CLI as the Python overlay. Install it explicitly with
`scripts/install-kolira.sh --only-gui --quick-switch-cpp`. This branch experiment
covers the overlay.

1. **The main GUI is Python (PySide6 + QML).** The application will not be
   rewritten in Rust, C++/Qt, nor any other GUI framework. There is no "Rust
   GUI" plan.
2. **Core and CLI are 100 % Rust; the GUI has a single core.** `gui/qt-app/src/core/rust_core/`
   provides the CLI binaries (`kolira`, `theme-menu`,
   `wallpaper-picker/next/prev` in `src/bin/`); the GUI talks to them through
   one Python adapter (`core/cli_core.py`, backend name `core`). All profile
   mutations, `status`, wallpaper logic, settings and the app registry live in
   Rust. The former second core — the `libkolira_core.so` shared library
   behind `ctypes` — was removed; do not reintroduce a second core.
3. **Bash is an exception, not an option.** A bash script may exist only where
   Rust genuinely cannot express the task or would cost roughly 20× the code
   with no measurable benefit — today that is limited to:
   - deployment/update/uninstall (`scripts/*.sh`),
   - the PySide6 launcher wrapper (`gui/qt-app/kolira-manager.sh`),
   - the test harness (`tests/test-scripts.sh`).
   No application logic lives in bash. External tools (kreadconfig6,
   kwriteconfig6, magick, plasma-apply-wallpaperimage, kitty, wofi) are
   binaries invoked from Rust/Python, not bash scripts.

When in doubt: new logic goes to the Rust core; GUI-only glue (Qt signal/slot,
QML mapping) goes to Python. If you think bash is needed, it is a decision to
be reviewed, not an implementation detail.

## Task tracking

- Read `tasks/README.md` first for current open work and verification limits.
- `tasks/*.md` record individual tasks, decisions, implementation and validation.
- `plans/*.md` contain implementation plans linked from tasks; they are not a separate queue.
- `docs/ROADMAP.md` summarises direction and completed work. Original `docs/TZ-*.md`
  specifications and historical unchecked lists do not by themselves mean open work.
- When completing a task, update its status and `tasks/README.md` together; distinguish
  implemented fixes from pending reproduction or live-session validation.

## Documentation rule (mandatory)

**Every code change must be reflected in the documentation in the same task.**
A change is not done until the docs agree with the code. At minimum:

1. Update the doc(s) that describe the changed behaviour. See the map below.
2. If a user-visible behaviour, path, default, CLI flag, setting, or contract
   changed, update the relevant README/docs text and any code example.
3. If a documented test count, file path, or architecture diagram becomes stale,
   fix it in the same task.
4. Keep code comments and docstrings in sync when they explain *why* something
   is done — stale rationale is worse than none.

### Where documentation lives

| Document | Covers |
|---|---|
| `README.md` | Install/usage, wallpapers, profiles, Theme Inspector, update/uninstall, rollback |
| `docs/CURRENT_APP.md` | Current app, tracked paths, directory layout, known limits |
| `docs/THEME_INSPECTOR.md` | Theme Inspector UX + architecture |
| `docs/ROLLBACK.md` | Backup layout and recovery |
| `docs/APPLY_PROTECTION.md` | Appearance lock, operation records, rollback and interruption recovery |
| `docs/ROADMAP.md` | Direction and completed work |
| `CHANGELOG.md` | What changed for users, per version: add every user-visible change under `Unreleased`; a release moves it under its version |
| `docs/TZ-QT-APP.md`, `docs/TZ-THEME-INSPECTOR.md` | Original specifications |
| `docs/TZ-THEME-REBUILD.md` | Target product/design spec for the theme-bundle rebuild |
| `docs/MCP.md` | Local MCP server usage, tool contract and safety notes |
| `docs/PALETTE.md` | base16 palette model, `kolira palette` CLI, base16 → KDE role mapping |
| `docs/THEMES.md` | Theme format (appearance-only snapshot + `theme.json`), per-file appearance policies, dependencies, save/apply/check/migrate, export/import |
| `docs/DEPENDENCIES.md` | Dependency registry, ownership, operations, cancellation, GUI and CLI |
| `gui/qt-app/README.md` | GUI details: cores, tray, theming, wallpapers, architecture, dev commands |

## Contracts that must not drift

- **Profile-name validation**: `^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$`, implemented
  identically in `gui/qt-app/src/core/paths.py` (`validate_profile_name`), the
  Rust CLI + core (`src/paths.rs`). Names are single
  path components; reject anything else (traversal, separators, leading dot).
- **XDG-aware paths**: live files resolve through `XDG_CONFIG_HOME` /
  `XDG_DATA_HOME` / `XDG_CACHE_HOME`. Data lives in
  `$XDG_CONFIG_HOME/kolira` (themes in `themes/`). Data under the
  historical names (`kde-theme-profile/`, `theme-profile/`, `profiles/`) is moved there on start, by
  Rust `paths.rs` (Python only resolves paths): nothing overwritten. A
  theme's *snapshot* keeps the `.config/...` layout inside.
- **Wallpaper list ordering**: implemented once in Rust for CLI and GUI —
  follow symlinks, extensions `jpg jpeg png webp bmp` (case-insensitive),
  byte/code-point order (`Vec<String>::sort()` / `sorted()`). See the table in
  `gui/qt-app/README.md`.
- **Saved-theme and Live drafts are separate.** The editors share controls
  where the Rust API supports editing the saved field. Other saved fields are
  read-only. Saving a saved-theme draft never applies it to the desktop.
- **`KTM_THEME_NO_APPLY=1`** disables external commands and D-Bus hooks (used by
  tests and dry runs).
- **JSONC files** (Zed / VS Code / Cursor / Obsidian / fastfetch) are patched by
  value position and never reserialised.
- **Appearance mutation lock**: profile Apply, Inspector, fields, app themes,
  palettes and wallpapers share Rust `operation::MutationGuard`. Keep lock order
  global appearance → Inspector session. Profile transactions go through
  `operation::run`; only a live lock owner blocks mutations. Keep interrupted
  records, backups and recovery errors visible without blocking later operations.
- **Single core**: `gui/qt-app/src/core/cli_core.py` shells to the Rust CLI for
  profile/wallpaper operations; the backend name is `core` (`auto` is the same
  thing). Select with `--core`, `$KTM_CORE` or *Settings → Core*.

## Verification (run before committing)

```bash
# Build the Rust CLI first
cd gui/qt-app/src/core/rust_core && cargo build --release && cargo test && cargo clippy --all-targets -- -D warnings

# Python tests (offscreen Qt; the current count is printed by pytest)
cd gui/qt-app && QT_QPA_PLATFORM=offscreen uv run --project . --extra dev pytest tests -q

# Bash + installer tests (~250 assertions) — from the repo root
bash tests/test-scripts.sh

# A friend's whole story on a clean machine (real KWin + plasmashell; slow, needs Docker)
docker build -t ktm-friend tests/e2e && docker run --rm --cap-add SYS_NICE -v "$PWD:/src:ro" -u friend ktm-friend \
  dbus-run-session -- bash /src/tests/e2e/friend-in-container.sh /src /tmp/out

# Shell static analysis (installer scripts)
shellcheck scripts/*.sh tests/test-scripts.sh

# QML lint
find gui/qt-app/qml -name '*.qml' -print0 | xargs -0 qmllint

# Translations (QML + Python → merged kolira_ru.qm)
python3 gui/qt-app/tools/update_translations.py
```

`ruff` / `mypy` configs exist but are **not** enforced by CI; do not churn the
codebase to satisfy them unless asked.

## Editing rules

1. Edit `gui/qt-app/src/core/rust_core/**` for the CLI and core; deploy with
   `scripts/install-kolira.sh` (builds with `cargo build --release`).
2. Edit `gui/qt-app/**` for the GUI; deploy with
   `scripts/install-kolira.sh` (use `--only-gui` for the app alone).
3. Do **not** edit `~/.config/kwinrc`, `plasmashellrc`, `kdeglobals` without a
   backup; do **not** edit Zen `prefs.js` (use the profile `user.js`).
4. Prefer `uv` for Python and `cargo` for Rust on this machine.
5. Keep writes to config files atomic and permission-preserving
   (Rust `gui/qt-app/src/core/rust_core/src/gui_api.rs::write_bytes`).

## License

MIT — see `LICENSE`. Remote: `github.com/cbr18/Kolira`.
