# Window corners across bundled themes

## Goal

Keep rounded window edges and their blur masks aligned at 15 px, with compact
8 px control corners, while preserving themes intentionally designed with
square frames.

## Decisions

- Store all geometry in the theme snapshots. The Rust core applies the files;
  it does not invent or normalize shape values at runtime.
- Set Better Blur DX `CornerRadius` and `RefractionCornerRadius` to 15.
- In themes that include Klassy settings, set window corners to 15; in included
  Klassy presets set custom titlebar button corners to 8.
- Store GTK CSD window/headerbar radius 15 and button/entry radius 8 in each
  rounded theme's GTK3/GTK4 `gtk.css`.
- Store Wofi window radius 15 and search/result control radius 8 in its theme
  CSS snapshots.
- Leave Paper and Minecraft unchanged; both explicitly use zero/square radius.
- Kvantum has no common numeric radius key. Its controls are drawn per theme in
  SVG assets, so preserve each bundled style's authored button shape.

## Scope

Update Asuka Eva 2, Dracula, Everforest, Frutiger Aero Light, Glass, Material
You and Sakura Dream. Recompute package export hashes and import these seven
packages locally with backups. Do not apply a theme to the desktop.

## Validation boundary

Check package values and export integrity. Live corner/blur alignment requires
visual confirmation in GTK apps and KWin; do not infer that from CSS alone.
