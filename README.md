# Kolira

**A theme manager for KDE Plasma that helps you change your desktop without losing the look you had before.**

[**English**](README.md) · [Русский](README_RU.md)

Kolira brings your desktop appearance into one place. Save the setup you like, build a new theme from installed components or a colour palette, preview what will change, and switch between themes from the desktop app or the command line.

A theme can cover more than Plasma colours: window decorations, icons, cursors, GTK/Qt settings, wallpaper, terminals and supported applications. You decide which parts belong to a theme.

> **What makes switching different?** If Theme A doesn't specify a cursor, Theme B changes it, and you switch back to A, Kolira can restore the cursor from before B. It tracks changes made during theme application instead of simply stacking settings on top of each other. See [theme restoration](docs/THEMES.md) for the details and limitations.

## What you can do

- **Save your current desktop** as a reusable theme. The installer can also save your original look on first setup.
- **Explore and apply themes** in a native Qt/QML + Kirigami app for Plasma 6.
- **Build a theme** from installed Plasma components or a Base16 palette, including palettes derived from your wallpaper.
- **Preview changes before applying**, including missing dependencies and possible resets.
- **Switch back safely.** Kolira makes backups, keeps an operation history and provides recovery tools.
- **Theme supported apps**, including editor integrations, terminals and other application-specific settings.
- **Manage wallpapers per theme** — image and video collections that download on demand; the active theme's visible photos prefetch in the background.
- **Switch from the desktop** with Quick Switch overlays for themes and wallpapers.
- **Automate switches** on a schedule, even when the app window is closed.
- **Use the CLI** for scripts, keyboard shortcuts and other workflows.

Kolira uses a Rust core for system operations. The graphical app talks to that same core, so CLI and GUI use the same theme logic.

## Installation

The binary archive installs with `./install.sh` and uses the bundled Rust and
Quick Switch binaries. See [binary installation](docs/BINARY_RELEASE.md).

Kolira targets **KDE Plasma 6 on Linux**. Building the GUI Quick Switch requires
CMake, a C++17 compiler and the Qt 6 Core, GUI, QML and Quick development files.
On Arch Linux, install these build dependencies with
`sudo pacman -S --needed base-devel cmake qt6-base qt6-declarative`.
See [dependencies](docs/DEPENDENCIES.md) for other components.

```bash
git clone https://github.com/cbr18/Kolira.git
cd Kolira
./scripts/install-kolira.sh
```

The installer installs the CLI and GUI and backs up files it replaces. On first installation, it normally saves your current appearance as `my-original-look` (unless you opt out).

For installation options:

```bash
./scripts/install-kolira.sh --help
```

To update an existing checkout:

```bash
./scripts/update-kolira.sh
```

For a Git checkout or linked worktree, check out a branch with an upstream.
The script fast-forwards that branch before running the installer.

The update replaces the Quick Switch implementation in place. It keeps the
existing shortcut entries, preferences and wallpaper library. The installer
builds the native overlay before replacing any installed files. A missing
build dependency leaves the existing installation usable. Use the full update when migrating from the Python overlay so the CLI and GUI update together.

**Before uninstalling:** the uninstall script can remove Kolira's saved themes, backups and preferences. Back up `~/.config/kolira/` if you want to keep them. See [uninstallation and recovery](docs/ROLLBACK.md).

## Getting started

Open **Kolira** from your application launcher, or try the CLI:

```bash
kolira list                         # Show available themes
kolira save my-desktop              # Save your current appearance
kolira preview Paper --json         # Inspect an apply preview
kolira apply Paper                  # Apply a theme
kolira apply my-desktop             # Return to your saved theme
kolira check Paper                  # Check missing resources
```

The repository includes ready-to-use themes. See [the theme collection](themes/README.md)
for the list and any additional requirements. The bundled Frutiger theme is
Frutiger Aero Light. Existing copies of the retired dark theme remain in user
data across updates.

### Make something of your own

```bash
kolira new forest --from=neutral-dark
kolira palette gallery gruv
kolira palette from-wallpaper
```

You can also build a theme in the graphical interface, using installed components, colours and supported app integrations. For the full workflow, see [themes](docs/THEMES.md) and [palettes](docs/PALETTE.md).

## Wallpapers

Open **Wallpapers** to browse the active theme's images and videos, add a file or an HTTPS link, hide bundled entries and choose a default. Photos of the active theme download in the background, so they become ready on their own; videos download on request and use the optional [Smart Video Wallpaper Reborn](https://aur.archlinux.org/packages/plasma6-wallpapers-smart-video-wallpaper-reborn) plugin.

**Open theme folder** opens the selected library folder. The open gallery
refreshes when files change there or in its subfolders. **Add link…** starts a
download from a direct HTTPS media URL and can use the filename as the title.
Unavailable entries appear under **Wallpaper errors**, with a retry action for
download failures. The theme export dialog previews files, links and omissions
and lets you select personal wallpapers for a private archive.

When FFmpeg is installed, Wallpapers and Quick Switch can make a preview image
from a local or already downloaded video. A poster supplied by the theme is
used first.

```bash
kolira wallpaper list
kolira wallpaper providers
kolira wallpaper prefetch            # background-download the active theme's photos
kolira wallpaper download everforest clouds-transformation
kolira wallpaper apply everforest clouds-transformation
```

Wallpaper Quick Switch (`Meta+Shift+K` when the shortcut is free) opens the
active theme's collection. Switch to **All** to see ready wallpapers across
themes and files in `~/.local/share/wallpapers/Kolira/`, including subfolders.
Theme media is installed under `wallpapers/Kolira/<theme>/`, with
`default/`, `download/`, `video/` and `video/download/` for the corresponding
files. Put your own files in the theme folder or a subfolder. Confirming
dismisses the picker so Plasma can fade between images on the desktop.
`wallpaper-next` and `wallpaper-prev` step through the active theme's ready
photos in **Theme** and record changes in History.
[Wallpaper Manager](docs/WALLPAPER_MANAGER.md)

## Quick Switch

A full-screen overlay for everyday switching that runs as its own process, so the main Kolira window stays closed.

```bash
kolira-quick-switch                # theme overlay
kolira-quick-switch --preview      # same interface without applying
kolira-quick-switch --wallpapers   # wallpaper overlay
```

The installer enables Quick Switch and assigns `Meta+K` on first setup when
the shortcut is free. Change it under **Settings → Quick Switch**. Use
`←`/`→` to choose, type to filter by name, and press `Esc` to close.
With a search active, arrows and Enter act on the matching cards only.
Animation speed controls the carousel and the transition around theme apply.
Turn off Apply animation or enable Reduced motion to apply immediately.
Press `Enter` to check the selected theme's resources and dependencies and
apply it. If another appearance change is running, Quick Switch keeps the
selected card so you can press `Enter` again when that change finishes.

## How safe is applying a theme?

Kolira prepares a preview and a backup before changing supported settings. Its apply journal helps restore settings that a previous theme changed, including settings absent from the theme you switch back to. It also aims to preserve later personal edits to supported INI/JSONC appearance settings.

This is not a substitute for a system backup, and restoration has documented limits. Read [apply protection](docs/APPLY_PROTECTION.md), [apply preview](docs/APPLY_PREVIEW.md) and [recovery](docs/ROLLBACK.md) before relying on it for important setups.

## Documentation

| Topic | Guide |
|---|---|
| Theme format, partial themes and restoration | [THEMES.md](docs/THEMES.md) |
| GUI and development | [GUI README](gui/qt-app/README.md) |
| Application integrations | [APPLICATIONS.md](docs/APPLICATIONS.md) |
| Dependencies | [DEPENDENCIES.md](docs/DEPENDENCIES.md) |
| Palette generation | [PALETTE.md](docs/PALETTE.md) |
| Wallpaper collections and providers | [WALLPAPER_MANAGER.md](docs/WALLPAPER_MANAGER.md) |
| Apply previews and protection | [APPLY_PREVIEW.md](docs/APPLY_PREVIEW.md) · [APPLY_PROTECTION.md](docs/APPLY_PROTECTION.md) |
| Recovery | [ROLLBACK.md](docs/ROLLBACK.md) |
| Scheduling | [SCHEDULING.md](docs/SCHEDULING.md) |
| Rust/GUI JSON API | [CORE_API.md](docs/CORE_API.md) |
| AI-agent MCP integration | [MCP.md](docs/MCP.md) |

## Contributing

Bug reports, ideas and pull requests are welcome. If you're changing how themes are applied or restored, please check the existing contracts and tests first: preserving a user's current desktop matters more than a clever shortcut.

## License

Kolira is released under the [MIT License](LICENSE).
