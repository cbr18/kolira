# Themes (theme packages)

Telegram/Kotatogram исключены из поддержки: старые targets и пути в темах
игнорируются, личные конфиги и данные клиентов сохраняются.
[Изменение и проверка](../tasks/2026_11_16_remove-telegram.md).

A **theme** is what the app manages. A theme is also the "snapshot" you go back
to after a mistake: apply it again and the look returns. There is no separate
"system snapshot" entity. Saving, applying, the themes shipped in the repository
and (planned) `.zip` export/import all use one format: the **theme package**.

A theme stores **everything that affects how the desktop looks — and nothing
else**: KDE colours and fonts, KWin effects and decoration, the look of window rules,
the look of panels and widgets (wallpaper, Panel Colorizer,
panel floating/opacity), GTK 3/4,
Kvantum, terminal colours/fonts/opacity, launchers (wofi), btop,
editor themes (Zed, VS Code, Cursor, Neovim), Zen/Firefox colours and day/night, Obsidian,
plus user-defined components and the wallpaper. Applying someone's theme (or
switching your own) never resets screen scaling, virtual desktops, tiling
layouts, key bindings, editor behaviour or an SSH host — nor the panel and
widget **layout**: which panels and widgets exist, where they sit, their sizes
and settings stay the user's (since 2026-11-05, `rust_core/src/layout.rs`).

### What is stored per file (`rust_core/src/appearance.rs`)

**Sizes never travel** — screens differ: font *families* are part of the look,
font sizes and the cursor size are the user's. Where a size lives inside a
font string (KDE `family,pointSize,pixelSize,…`, GTK `family size`), apply
takes the family from the theme and keeps the live size.

| File | Stored and applied | Left alone |
|---|---|---|
| `kdeglobals` | `[Colors:*]`, `[ColorEffects:*]`, `[WM]`, `[Icons]`, `[General]` font families including the active window title font (`activeFont`, live sizes kept), ColorScheme/Accent*, `KDE` LookAndFeelPackage/widgetStyle/contrast/AnimationDurationFactor | `[KScreen]` scaling, `TerminalApplication`, `[KFileDialog Settings]`, `[PreviewSettings]`, other `[KDE]` behaviour |
| `kwinrc` | `[Effect-*]`, `[Round-Corners]` (Rounded Corners effect), `[org.kde.kdecoration2]`, effect switches in `[Plugins]`. Better Blur DX in the bundled themes blurs everything except `WindowClasses=plasmashell\\nswaync\\norg.telegram.desktop\\nTelegramDesktop\\nkotatogramdesktop\\nKotatogramDesktop`: forced blur covers the whole surface, so panels and notifications, whose surfaces have transparent margins, use the exact area they request instead of getting a halo; Telegram and Kotatogram are excluded (their app_id and X11 `StartupWMClass`). The test checks the required classes individually and accepts additional classes in any order. The corner radius is one value per theme (see below). The settings of an effect the theme keeps off are left out (`<id>Enabled=false`, or no key for `translucency`/`blurplus`, which are off by default) | `[Desktops]`, `[Tiling]`, `[Windows]`, `[Wayland]`, KWin *scripts* in `[Plugins]` (krohnkite, snapping…); the live settings of an effect the theme keeps off |
| `kwinrulesrc` | rules with a look property, reduced to their match keys (`Description`, `wmclass*`, `title*`, `types`, …) and look properties (`opacityactive/inactive`, `noborder`, `decocolor`, `decorationpolicy` + their `…rule`); merged by id — a live rule with the same id keeps its behaviour keys. The rule list is written in the live file's format (KWin 6: `Order=`, older: `count`/`rules`) | the user's other rules; position, size, desktops, shortcuts and other behaviour properties |
| `plasmarc` | `[Theme]` | `[Wallpapers]` list |
| `plasmashellrc` | per panel `[PlasmaViews][Panel N]` `floating`, `panelOpacity`; a live panel takes the theme panel with the same id, else the one on the same screen edge, else the first | thickness, lengths, alignment, offsets, auto-hide (`panelVisibility`), `[Updates]` |
| `plasma-org.kde.plasma.desktop-appletsrc` | per containment only `plugin`/`formfactor`/`location`/`lastScreen`/`wallpaperplugin` (to match, never restored); each desktop's active wallpaper plugin settings → the live desktop on the same screen (else the first); look keys of widgets the user already has — Panel Colorizer `globalSettings`/`configurationOverrides`/`isEnabled`/`hideWidget` — the n-th live widget of a kind takes the theme's n-th (else first). A Panel Colorizer switched off in the theme keeps only `isEnabled=false`: applying turns the user's off, keeps their styling, and it is not a dependency | which panels and widgets exist, their order and place, every other widget setting (favourites, weather location, clock format…), activities, desktop icons; a theme never adds a widget — a styled one the user lacks is simply not styled |
| GTK `settings.ini` | theme, icons, cursor theme, font family (live size kept), dark preference, title-bar buttons, animations, font rendering; apply also syncs `font-name` to GSettings while preserving the independent `monospace-font-name` preference. Apply and `field set` write `gtk-theme` and `color-scheme` to GSettings `org.gnome.desktop.interface` (Wayland GTK 3 apps, Firefox and Zen included, read the theme there, and a stale dark theme gives a light browser white system text) | cursor size, cursor blinking, sounds, `gtk-modules`, … |
| `kcminputrc` | `[Mouse] cursorTheme` | cursor size, mouse settings |
| `btop.conf` | `color_theme`, `theme_background`, `truecolor`, `rounded_corners`, `graph_symbol*` | ~70 behaviour keys |
| VS Code / Cursor `settings.json` | `workbench.colorTheme`/`iconTheme`/`productIconTheme`/`colorCustomizations`, `editor.tokenColorCustomizations`, editor/terminal font family, weight, ligatures, line highlight, APC / Animations / Custom UI Style keys | font sizes, line height, everything else (SSH hosts, AI, wrapping, …) |
| Zed `settings.json` | `theme`, `icon_theme`, `ui_font_family/features/weight`, `buffer_font_family/features/weight`, `theme_overrides` | font sizes, agent/models, panels, keymap, sessions, … |
| kitty | `kitty/kolira.conf` (font faces, colours, cursor, opacity/blur, padding, borders, tab bar) | `kitty.conf` — keeps `font_size`/`modify_font` and gains `include kolira.conf` (last line) |
| Discord (Vencord / Vesktop) | When a snapshot selects only `kolira.theme.css` and has no theme links, Apply keeps personal selections and links, enables the Kolira stylesheet once and overlays any explicit transparency setting. Other explicit selections retain snapshot semantics. `themes/` (CSS themes) + `settings/settings.json` `enabledThemes`/`themeLinks`/`transparent` (translucent window); Vesktop ↔ Vencord themes map to whichever client the receiver has | every other client setting; stock Discord has no themes → `discord-client` dependency |
| Spotify (Spicetify) | `Themes/` + `config-xpui.ini` `[Setting]` `current_theme`, `color_scheme`, `inject_css`, `replace_colors`, `overwrite_assets`, `inject_theme_js`; apply runs `spicetify apply` | `spotify_path`, `prefs_path`, extensions, custom apps; Spicetify itself is a dependency (`spicetify-cli`) |
| oh-my-posh | the prompt theme the shell's `oh-my-posh init … --config` line uses, stored as `oh-my-posh/kolira.omp.json` | `config.fish` / `.zshrc` / `.bashrc` — only the `--config` path of an existing init line is changed (never added); oh-my-posh is a dependency |
| fish | `fish_variables` lines `SETUVAR fish_color_*` / `fish_pager_color_*` | other universal variables (`fish_user_paths`, …) |
| Ghostty | `ghostty/kolira` (colours, palette, opacity/blur, font families, padding) | `config` — keeps the rest and gains `config-file = ?kolira` (last) |
| cava | `[color]` (running cava reloaded with SIGUSR1) | every other section |
| yazi | `theme.toml`, `flavors/` (whole) | `yazi.toml`, `keymap.toml` |
| bat | `config` lines `--theme…` / `--italic-text…`, `themes/` (then `bat cache --build`) | other `config` lines |
| Konsole / Yakuake | the default profile's `[Appearance]` (`ColorScheme`, font family — live size kept) + its `.colorscheme` (whole: colours, opacity, blur; travels as an asset) | the profile's command, scrolling, keys…; without a profile a `Theme Profile` (`Parent=FALLBACK/`) is created and made default |
| Zen / Firefox (default profile from `installs.ini`/`profiles.ini`) | Native palette accent and day/night in `user.js`; native on-accent contrast pair. Applying Zen appearance can detach Noctalia imports from the two profile stylesheets | personal CSS, transparency/density/layout, privacy, addons and selected browser theme; `prefs.js` never edited |
| Neovim | Data-only `nvim/kolira-palette.json`, fixed Kolira colorscheme + after/plugin loader | init.lua/init.vim, plugin specs, personal Lua |
| Obsidian | Selected vaults: `baseTheme` / legacy `theme`, `cssTheme`, `enabledCssSnippets`, own snippet, active custom theme; portable numbered snapshot slots | font sizes, notes, vault index, Preferences, plugins, unselected vaults |
| Alacritty | `alacritty/kolira.toml` (`[colors.*]`, `[font]` faces, window opacity/blur/padding/decorations, cursor style) | `[font] size`/offsets; `alacritty.toml` gains `general.import` |
| everything else (Klassy, Breeze, GTK CSS, wofi CSS, Trolltech palette, Kvantum, colour schemes, L&F) | whole file (a Look & Feel package without its `contents/layouts/` scripts). `breezerc` only when the widget style or window decoration is Breeze (absent keys mean Breeze), `klassy/` only when either is Klassy | when not stored: the user's own `breezerc` / `klassy/` |

A partial `kdeglobals` is merged into the baseline restored by the previous
theme's journal. Omitted individual settings such as `AccentColor`, fonts or
icons keep their baseline values. A saved color scheme with color groups
replaces those groups together. A profile with individual color roles and no
scheme changes only the supplied roles.

**Corner radius is one value per theme.** Each bundled theme uses a single
radius R everywhere it is configurable: the Klassy `WindowCornerRadius` (or the
KWin `Round-Corners` effect's `Size`/`InactiveCornerRadius` for the Aurorae
themes), Better Blur DX `RefractionCornerRadius` (and `CornerRadius` when the
key is present), and every wofi `border-radius` (outer window, `#input`,
`#entry`, `#img`). The Aurorae SVG geometry (`Se7enAero`) is baked into the
asset and is not a config key. Current R: glass/dracula/everforest 10,
material-you 14, sakura-dream 12, minecraft-overworld-dark 0, Paper 0,
frutiger-aero-light 10.

VS Code, Code - OSS, Cursor, btop and Zed also overlay their supplied appearance
keys on the restored baseline. A profile that sets only the app's theme
preserves other appearance choices in the same settings file.
Zed's object-valued `theme` can provide any of `mode`, `light` and `dark`.
Each is merged independently. Applying a legacy string selects a fixed theme.
Zen overlays the supplied browser appearance preferences on the restored
baseline. An optional `zen_overrides` object has `accent` and `mode` flags.
Each flag marks an explicit value or deliberate omission in `user.js` and
suppresses Base16 generation for that field.
An optional `obsidian_overrides` object applies an explicit `mode` or `theme`
to the locally selected vaults. Each field contains `{"value":"…"}` or
`"exclude"`. Vault-local values are taken from portable snapshot slots when
the field has no override. A missing community theme leaves the vault's
current theme selector in place.

Browser colour files and day/night prefs survive export even when the snapshot
profile name differs from the exporter’s current profile.

Browser profile folders have a random name per install (`gp0y8wrv.Default
(release)`): a theme made elsewhere stores its files under the author's
folder, and apply maps them to the receiver's default profile (Zen, Firefox);
the same for Konsole's default profile.

**What this machine lacks stays as it is.** An icon theme, cursor, GTK theme, window
decoration or Plasma style that is not installed is not switched to: the current one
stays and `skipped` in the report says so. Applying it would leave blank icons or
a KWin without its decoration.

**Downloads come first.** The window's Apply lists what is missing before anything
changes: *Download and apply* or *Apply without them*. Each item has its own limit
and a failed one costs only itself; the terminal for system packages is waited for.
Every external tool has a limit (`KTM_COMMAND_TIMEOUT`, 60 s) and each step goes to
`<theme root>/apply.log` at once, so after a freeze its last line names the step.

**A config file absent from a theme preserves the restored user baseline.**
Before applying the next theme, the journal reverses changes made by the previous
one. An omitted config is then left alone: a theme without Vesktop/Konsole files
returns their original appearance, rather than deleting theme keys or forcing
application defaults. First applying a theme without a config leaves that config
unchanged. A `kolira*` filename alone is not proof that the file belongs to Apply.

Mixed files are **merged** on apply: the theme's allowed keys are written,
allowed keys the theme lacks are removed (e.g. a fixed accent the theme does
not have), every other key keeps the user's value. JSON-with-comments files are
patched by position (comments, order and other keys stay). kitty/Alacritty use
the ricers' approach: the look lives in its own file the user's config
includes; the first save, palette apply or theme apply moves the look out of
`kitty.conf`/`alacritty.toml` into those files (the original goes to
`backups/pre-split-<app>-…` or the pre-apply backup). Before splitting the
configuration, save checks the existing host and include files. A read error
or an invalid Alacritty include aborts the split and reports the affected path.

When applying after Noctalia, Kolira repairs the known missing delimiter in
the Alacritty import array only if the complete file then parses. Other live
Alacritty errors leave both files intact and appear as a skip warning while
the rest of the theme applies. The managed import has a trailing comma in
`general.import` so Noctalia can append its import later.

Theme Apply removes the known Noctalia imports when setting Kitty or Foot
colors, and removes the two Zen CSS imports from eligible default profiles.
GTK CSS merges the remaining personal rules with the theme when detaching
the known Noctalia import. Kolira's generated Discord theme disables known
Noctalia themes, including System24 when its file identifies the Noctalia
variant. Obsidian removes the enabled Noctalia snippet from the selected
vault when its CSS identifies the generated snippet. The template resources
remain available for the next switch. btop keeps a single `color_theme`
selector. Neovim loads the Kolira color scheme on startup with its own loader.

When removing the only Foot include for Noctalia, Kolira places `[main]`
after the color sections so the next Noctalia import takes precedence.
Other includes keep their ordering. A saved tmux or WezTerm palette alone
does not trigger creation of a startup script without a host configuration
or an installed executable.

The dependency registry and audit resolve inherited icons from local and
bundled `index.theme` files on each refresh. These optional additions leave
the manifest and its installation indices intact. See [dependencies](DEPENDENCIES.md).

Packages can set `zen_gradient` in `theme.json`. With
`{"mode":"preserve"}`, the current Zen gradient stays as it is and a
pending gradient update is cancelled. With `"mode":"custom"`, provide
`primary` as three RGB integers, `secondary` as `#RRGGBBAA`, `opacity`
between 0 and 1, `texture` as `none` or `grain`, and
`texture_intensity` between 0 and 1. A package without this field derives
a gradient from its palette, including the palette file in older snapshots.
Without a palette, Kolira preserves the gradient. Custom and derived
gradients apply only to an existing gradient in the uniquely named
`Space` workspace. Renaming a theme preserves its Zen gradient policy.

Not stored, because they are not appearance: `QtProject.conf` (file-dialog
state), `obsidian.json` (vault list) and Obsidian `Preferences` (spellcheck,
zoom). Desktop icons, panel/widget layouts and Look & Feel layout scripts are
not stored either (see the table). Themes saved before 2026-11-05 carry the
whole `appletsrc`, `plasmashellrc` geometry, behaviour window rules and
`contents/layouts/`, and before 2026-11-07 also settings their look does not use
(`breezerc`, `klassy/`, off effects, a switched-off Panel Colorizer's styling):
apply reads only the look from the mixed files (the same filter), and
`kolira prune NAME|--all` reduces them on disk (backup first).

**The look before the app** is kept: the first install, with no themes yet, saves
it as the theme `my-original-look` (`install-kolira.sh
--no-original-theme` skips it; offline, so it carries no store sources).

**Switching back leaves nothing behind** (`rust_core/src/undo.rs`). A theme only
says what it contains, so each apply first undoes what the previous one left, from
a journal in `<theme root>/apply-journal/` (local state, never in a theme):

- every actual file change, including mixed configs, has before/after content
  and permissions; exact originals are private, hashed blobs in `originals/`;
- unchanged theme-created files are removed and replaced/deleted files regain
  their exact originals. Pre-existing empty directories are preserved;
- mixed INI/JSONC configs restore only values still equal to what Apply wrote.
  Unrelated later settings, comments, nested JSON edits and user-added list items
  remain. Host-config line hunks are reversed only when they match unambiguously;
- generated prompt/include files are retained if a surviving, personally edited
  host still references them. Otherwise both host and generated file return to
  their original state;
- GSettings returns to its earlier value only while still matching Apply's last
  value. Legacy `monospace-font-name` entries remain ignored;
- browser prefs: a pref set in `user.js` stays in `prefs.js`, so the earlier value
  (or, for known look prefs, the default) is written to `user.js` for the next start.

A newly applied theme's explicit config still owns its curated appearance keys;
within a provided file omitted appearance keys use the normal per-file merge
policy. Omission of the *whole config* no longer requests a default/reset.
Older journals retain their supported records; values old code never recorded
cannot be reconstructed automatically. Pre-apply backups/history remain available
for explicit recovery of those old operations.

Applying also skips the config folder of a program this machine lacks (no
`~/.config/Cursor`, no `~/obsidian`), writes Zen files to the receiver's default
profile, keeps the receiver's launcher unchanged, and a save records the GTK theme GSettings really reports when it differs
from `settings.ini` (`gsettings_gtk_theme` in `theme.json`). External tools cannot
hang an apply: each is stopped after 60 s (`KTM_COMMAND_TIMEOUT`), and a Kvantum
theme that is not installed is not handed to `kvantummanager`. Checked by
`tests/e2e/`: `friend-in-container.sh` runs the whole story in a clean container
with a real KWin and plasmashell (see `tests/e2e/Dockerfile`).

> 2026-11-04: a short-lived values-only format (`theme@1`: only the 71 registry
> fields) lost terminal colours, GTK4, wofi, Zen, KWin effect toggles and more.
> Do not reintroduce it. Every change to theme storage must be verified by
> applying each theme and diffing the live files against its snapshot.

```
<themes>/<name>/                 # ~/.config/kolira/themes/<name>
├── theme.json                     # describes the theme (schema kolira/theme@2)
├── manifest.json, manifest.txt    # tracked paths, components, created
├── wallpaper/<file> + source      # optional
├── .config/…, .local/share/…,     # the files themselves, at their
└── .zen/…, obsidian/…             #   $HOME-relative paths
```

**Only the theme's own assets.** From folders that collect many themes
(colour schemes, Kvantum, Look & Feel, btop/Zed themes) a theme stores just
what it uses — the active scheme, Kvantum family, Global Theme, btop/Zed theme
file — and applying restores exactly
those (listed in `theme.json` `assets`), backed up like every other file. (Until
2026-11-05 the registry hard-coded one user's assets, so every theme carried
every other theme's Sandstone, glass/paper Look & Feel, noctalia/paper btop
themes and all Zed themes; `kolira prune NAME|--all` removes such
leftovers, plus files no longer tracked and old `metadata/` diagnostics, after
copying the theme to `backups/pre-prune-<name>-…`.) Themes carry no
`metadata/kde` diagnostics any more (pre-apply backups still do).

Local assets the theme uses live inside the snapshot at their `$HOME`-relative
path: `.local/share/color-schemes/<Name>.colors`, the active Kvantum family dir
`.config/Kvantum/<Family>/`, `.local/share/plasma/look-and-feel/<id>/`, a user
Plasma style `.local/share/plasma/desktoptheme/<id>/`, a user Aurorae window
decoration `.local/share/aurorae/themes/<name>/` (field `decoration_theme` =
`__aurorae__svg__<name>`), btop and Zed theme files. A store decoration the
author may not redistribute is withheld by `export --public` and becomes a
dependency; a derivative with a free licence (frutiger-aero-light's
`Se7enAeroLight`, GPL-2) travels inside the theme.

Asset destinations are validated by Rust at import/load and again before apply:
each kind has an appearance-only container (colour schemes, Kvantum, Look & Feel,
Plasma styles, Aurorae, icon themes, btop/Zed themes, Konsole `.colorscheme`, or `wallpaper/`).
Unknown kinds, absolute/traversing paths and container ancestors are rejected;
an asset cannot request a write to an unrelated HOME file. Apply checks source
and destination asset links before dependency installation or backups. Links
inside an asset or below its destination container are rejected; relocating the
container itself, including through XDG, remains supported. Legacy fastfetch
assets are ignored as before. These checks do not make external dependencies
or a complete theme application transactional.

`bat cache --build` uses the common external-command timeout. Its failure or
timeout is included in `apply --json` `errors`; the completed file restoration
and its backup remain available.

See [APPLICATIONS.md](APPLICATIONS.md) for the app contracts (P0 1–20),
Obsidian vault selection, browser restrictions, editor registration and runtime limits.

## `theme.json`

| Key | Meaning |
|---|---|
| `schema` | `kolira/theme@2` |
| `name`, `description`, `created`, `generator` | metadata (`description` here is authoritative) |
| `values` | field id → value, read from the snapshot through the shared registry `gui/qt-app/src/core/theme_fields.json`: what the GUI's profile view shows and what `check` verifies. Informational: apply restores the files. |
| `palette` | base16 palette + accent (see `docs/PALETTE.md`) when the colour scheme is generated from it, else `null` |
| `wallpaper` | Portable path `wallpaper/<file>`; the installed default lives under `$XDG_DATA_HOME/wallpapers/Kolira/<theme>/default/`. `null` leaves the baseline wallpaper unless a collection entry applies. Explicit `--keep-wallpaper` preserves the current wallpaper. |
| `wallpaper_collection` | Optional portable image and video entries, local posters and a default ID. Existing `wallpaper` can supply a static fallback. See [Wallpaper Manager](WALLPAPER_MANAGER.md). |
| `assets[]` | `{kind, name, path, origin: generated\|user, redistributable}` — local assets, `path` inside the theme |
| `sources` | field id → `{store, id, url}`: editor-theme extensions (`vscode-marketplace`, `open-vsx`, `zed`) |
| `app_targets[]` | Explicit generated palette targets: `discord`, `konsole`, `ghostty`, `cava`, `firefox`, `zen`, `neovim`, `obsidian`, `pywalfox`, `kitty`; requires `palette`. Defaults to empty, preserving snapshot-only themes. |
| `editor_themes[]` | `{editor, store, id, version, url, local_path, native_watch}` — editor themes bundled with or referenced by this theme, cached under `assets/editor-themes/<editor>/<id>/`; normal apply is offline, explicit `--install-missing` can prepare a missing cache |
| `dependencies[]` | `{kind, name, source, id, title, url, exact}` — everything the theme needs that does not travel inside it (see *Dependencies*) |
| `appearance_only` | the stored files hold only the look |

System resources (Breeze, `/usr/share/Kvantum/*`, icon themes, Zed and VS Code
built-ins, …) are referenced by name, not copied. Editor themes from the VS Code
Marketplace / Open VSX / Zed extensions are referenced through `sources`.
`kolira save` copies the active installed VS Code/Cursor extension into
`assets/editor-themes/<editor>/<id>/` without network access. A store reference
without a cache can be prepared explicitly with `apply --install-missing`;
normal/confirmed apply never downloads it. With `--without-dependencies`, this
preparation is disabled. Missing enabled caches fail before live writes when the
editor is configured here; editors absent on this machine are skipped.

Authors may bundle an unpacked extension directory containing `package.json`
and theme files, or Zed JSON files, and reference it with `store: "local"` and
`local_path`. Paths must stay under `assets/editor-themes/`; links in editor
caches are rejected. Supported editor IDs are `vscode`, `cursor`, `vscodium`,
`windsurf`, and `zed`. Automatic capture currently discovers VS Code and Cursor;
other editors need explicit metadata. `version` and `url` are optional hints,
`enabled` defaults to true. A standalone `.vsix` path and `save --vscode-theme`
are not CLI interfaces.

Private export/import includes these caches. `export --public` omits editor
binaries because their redistribution rights are not recorded; URL references
remain, while local-only entries are disabled in that public export.

## CLI

```bash
kolira save NAME [--description=...] [--no-wallpaper]
kolira new NAME --from=neutral-light|neutral-dark|THEME [--description=...]
kolira look-and-feel NAME           # the live look as a Global Theme (no layout)
kolira apply NAME [--keep-wallpaper] [--install-missing] [--json]
kolira check NAME [--json]          # what the theme references but this machine lacks
kolira lint NAME [--json]           # authoring problems check cannot see (see below)
kolira migrate NAME|--all           # convert a snapshot into a package, keeping the original
kolira prune NAME|--all             # drop what is not part of the theme, incl. layouts (backup first)
kolira export NAME [--out=FILE.zip | --dir=DIR] [--no-wallpaper] [--public]
kolira license NAME ASSET --license=SPDX [--source=URL] [--no-redistribute]
kolira import FILE.zip|DIR [--name=NEW] [--force] [--apply] [--json]
kolira bundled sync THEMES_DIR      # add new ready themes, update unchanged ones
kolira deps NAME [--refresh] [--install[=all|0,2]] [--json]
kolira actions NAME [--json]        # what applying leaves to do (restarts or native appearance controls)
kolira action ID                    # do one: vesktop, discord, zen, firefox
kolira automation [--json] | set KEY=ask|always|never … | ask   # the user's choices
```

- **save** snapshots the look of every tracked file (filtered as above; old
  version of the theme → `backups/pre-save-<name>-…`), copies in local assets
  that are not tracked files, and writes `theme.json` (`appearance_only: true`).
  `--no-wallpaper` drops `wallpaper/`.
  Licences: generated assets get theirs on every save (colour/Konsole schemes
  MIT; a Kvantum recolour follows its base — see `docs/PALETTE.md`); marks set
  with `kolira license` carry over across re-saves, including a hand
  mark on a generated asset (Paper's Breeze-derived scheme).
- **apply** (full theme apply):
  - **Stage 1 — blocking, under `MutationGuard`** (default): restores KDE Plasma,
    KWin, Qt, GTK, wallpaper from the theme snapshot. With GTK 4 selected,
    Apply preserves an explicit `gtk-4.0/kolira.css` from the snapshot, including
    its translucency and custom rules. If the resource is absent, the package
    palette supplies it. With neither resource nor palette, Kolira removes its
    managed import and CSS. A manual restore point restores the recorded GTK 4
    host and override files byte for byte, including recorded absence.
    Pre-apply backup, plasmashell
    stopped and restarted, colour scheme / accent / widget style / KWin effects /
    kitty re-applied.
    Window/control geometry stays in each theme's snapshot files: rounded
    themes set 15 px window corners and 8 px GTK controls; included Klassy
    presets set 15 px windows and 8 px titlebar buttons; Wofi snapshots use
    15 px windows and 8 px search/results controls. Paper and Minecraft retain
    square corners. Kvantum control shapes are drawn into each selected style's
    SVG assets and have no shared numeric radius setting.
  - **Stage 2 — follow-up under the same `MutationGuard`, no second Plasma
    restart**: cached editor installation and palette-generated Discord/Vesktop/
    Vencord, Konsole/Yakuake, Kitty, Ghostty, Cava,
    Neovim, Obsidian and browser colour resources. Both stages
    share preview, backup, rollback and the next-theme journal. The command waits
    for completion; the GUI executes it on a worker thread.
    Editors receive a complete `kolira-cache.<publisher>-<name>-kolira` extension directory;
    existing installed extensions are kept. Only theme contributions are enabled,
    with `"_watch": true` when requested; executable extension entry points and
    unrelated contributions are removed from the installed manifest. Reload
    behavior still depends on the editor/version. VSCodium uses `.vscode-oss`.
    Zed JSON files go to `$XDG_CONFIG_HOME/zed/themes/`.
    Palette follow-ups run only for the explicit `app_targets[]` list (empty
    by default). Merely carrying a palette does not opt all installed apps in.
    Explicit app resources carried in the snapshot take priority over generation.
    Zen/Firefox get native accent and day/night preferences, without CSS imports;
    only colours and day/night change. Disabled personal stylesheets are not
    silently enabled. A browser restart may be needed. Chromium Preferences is not tracked or rewritten;
    Chromium theme support is deferred until a supported contract is implemented.
  - `--without-sync`: skips generated follow-ups and cached editor installation.
    Saved application configs still restore with the snapshot. The same option
    is in the GUI Apply preview; changing it recalculates and invalidates the token.
  1. `--install-missing`: installs missing VS Code / Cursor / Zed themes from
     their official stores;
  2. `--keep-wallpaper`: leaves the current wallpaper even when the theme
     carries one;
  3. `--without-dependencies`: suppresses dependency installation and editor-cache downloads;
  4. `--preview-token=HASH`: confirmed preview token (GUI/MCP);
  5. `--json`: prints `{applied, skipped, installed, synced, missing, errors,
     backup}` (used by the GUI and MCP).
- **new** starts a theme (`rust_core/src/constructor.rs`). From
  `neutral-light`/`neutral-dark` it applies a neutral template to the live
  session — Breeze colour scheme, widget style, icons, cursor, Plasma style and
  window decoration, Breeze GTK, no blur, no translucency, opaque kitty/Alacritty,
  and saves it under NAME. From an existing THEME it copies
  that theme under NAME and applies it. Either way NAME becomes the active
  theme; the user then changes the live look and saves over it. Applying makes
  the usual pre-apply backup first.
- **look-and-feel** writes `~/.local/share/plasma/look-and-feel/kolira-<name>/`
  (`metadata.json` + `contents/defaults`: colour scheme, widget style, icons,
  cursor, Plasma style, window decoration — never a layout, so choosing it in
  System Settings does not touch panels) and selects it (only the
  `LookAndFeelPackage` key; the look is already live). The next save carries it
  as the theme's own generated asset (MIT).
- **check** lists what the theme references but this machine lacks; exit code 0.
- **migrate** normalizes a private copy of the snapshot and adds `theme.json`.
  Recognized appearance and application overrides from `theme-bundle.json`
  take precedence over the snapshot. An available wallpaper referenced only
  by its original path is copied into the package. Kolira keeps the name and
  original metadata and retains the old snapshot under
  `backups/pre-normalize-<name>-…/snapshot`. The original stays readable if
  conversion fails. An unsupported explicit override, a global theme selection
  whose appearance was never captured, or a missing wallpaper stops conversion
  with a diagnostic. Repeating migration on a converted theme
  reuses the package. Save a new snapshot to replace a values-only `theme@1` theme.

`kolira field set` (interactive edits from the GUI's Theme page) applies
single values: command first (`plasma-apply-colorscheme`,
`plasma-apply-lookandfeel -a`, `kvantummanager`, …), then the key is read back
and written directly if the tool did not store it
(`plasma-apply-colorscheme --accent-color` reports success without writing
`AccentColor`).

## GUI

- **Save Profile** dialog: name, description, *Include the current wallpaper*,
  *Create a Look & Feel package for this theme* (runs `look-and-feel` before
  saving, so the package is part of the theme).
- **New theme…** (profiles toolbar): name and base — *Neutral, light/dark*
  or *Copy of "X"* for each theme — then `kolira new`; a warning says
  that starting replaces the current look (a backup is made).
- **Apply** prepares legacy snapshots as packages before showing the
  confirmation. The confirmation offers *Keep the current wallpaper*.
- After applying or importing, a **This Theme Needs** dialog lists the missing
  dependencies with their source: store items have a checkbox (exact matches
  ticked, search results unticked until confirmed), system packages show the
  command; **Install selected** installs them and (optionally) applies the
  theme again.
- The Theme page opens saved packages for editing. For older snapshots,
  **Convert theme** prepares the package and opens it for editing without
  applying changes to the desktop.

## MCP

`create_profile` (`includeWallpaper`), `apply_profile` (`keepWallpaper`,
`installMissing`, returns `missing`/`installed`), `validate_profile` (returns
`missing`), `list_dependencies`, `install_dependencies`. See `docs/MCP.md`.

## Dependencies

Detected when a theme is saved (`rust_core/src/deps.rs`) for every asset it
references but does not carry: icons, cursors, GTK, Kvantum, Plasma style,
Global Theme, colour scheme, window decoration (plugin or Aurorae),
third-party KWin effects the theme switches on (`kwin-effect`: Better Blur DX,
Rounded Corners… — the package owning the plugin, or the store item of a
scripted effect), panel
widgets the user installed, editor themes, the Firefox theme add-on
(`amo`: link to addons.mozilla.org — add-ons are installed from inside
Firefox), a Discord theming client (`discord-client`: Vesktop from the AUR or
Vencord), oh-my-posh for a prompt theme. The login screen (SDDM) is not touched, read or
listed: it is system-wide, outside what a theme can give back (older themes that
list it are read without it). KDE's own assets (Breeze, Oxygen,
`org.kde.*`) are never dependencies. Sources, in order:

1. **KDE Store, exact** — KDE's KNewStuff registries
   (`~/.local/share/knewstuff3/*.knsregistry`, written by *Get New…*) record the
   store id of everything installed that way; items fetched by `deps --install`
   are recorded the same way in `<kolira data>/installed-assets.json`
   (schema 2: `sources` keeps path → store id/title, `resources` keeps dependency
   requirements, ownership and factual state), so re-saving a theme keeps their exact source;
2. **package** — `pacman -Qqo` on any installed copy (repo or AUR; a user copy
   shadowing a packaged one — Klassy's generated icons — is looked through);
3. **editor stores** — the installed VS Code / Cursor extension or Zed
   extension — ours (`zed/themes/<extension>--<file>.json`) or one Zed
   installed itself (`zed/extensions/installed/<extension>/`) (an editor that is not installed on this machine — no binary on
   PATH, no Flatpak — gets nothing: its theme is neither listed by `deps`,
   nor downloaded, nor reported missing by `check`/`apply`); VS Code and Cursor share extensions, so when one editor is not
   installed but names the same theme as the other, the other's extension id
   is used (VS Code Marketplace / Open VSX);
4. **KDE Store, search** (`exact: false`) — the OCS API searched by name within
   the right category, ranked (exact title, acronym like YAMIS = *Yet Another
   Monochrome Icon Set*, KDE/Plasma builds over forks); shown for confirmation;
5. otherwise just a KDE Store search link.

`kolira deps NAME` lists those not installed here (`--json` for the
GUI/MCP; the apply and import reports carry them as `dependencies`).
`--install` fetches them from the official source: KDE Store items through the
OCS API (`api.kde-look.org`) — Plasma styles, Global Themes and widgets with
`kpackagetool6`, icons/cursors/GTK/Kvantum/Aurorae unpacked into the user's
folders (zip via enclosed names, tarballs via `tar`; symlinks escaping the
tree are dropped; an existing folder is never overwritten), colour schemes
copied; editor themes via their stores. **System packages**
(they need root) go to one terminal the user sees, and the app waits for it — konsole, kitty, alacritty
or ghostty, the first installed — running one command for all of them
(`yay`/`paru -S --needed …`, or `sudo pacman -S --needed …` for repository-only
packages without an AUR helper); the user types their
own password there; the Rust terminal worker invokes the package manager and
publishes its result without waiting for an extra Enter. The GUI never asks for
or stores the password. Package identifiers are validated before invocation.
Aurorae decorations are looked up in
both the "Aurorae" and "Window Decorations" store categories. An icon theme
made for GNOME (Seven Icons: `Inherits=Humanity,…,gnome,hicolor`) lacks KDE's
action icons — `configure`, `document-edit` — and icon-only buttons in Plasma
(Desktop Effects' *Configure*) come out empty, so an icon theme we install gets
`breeze` before `hicolor` in its `Inherits`. Without a terminal the report carries the
command to run. Network access
follows *Settings → Network* (`KTM_OFFLINE=1` turns it off); `--refresh`
re-detects the dependencies of a theme saved earlier (a display name found
before is kept when this machine cannot tell it, e.g. VS Code not installed).

The **Dependencies** page manages a persistent registry shared by CLI, installer
and GUI: checkbox selection, separate name/category columns, bulk installation,
removal and reinstall, affected-theme confirmation, progress and cancellation.
Existing external or modified resources are protected. Remembered store/package
choices use the existing automation policies; search candidates still require
confirmation. See [Dependency management](DEPENDENCIES.md) for migration, ownership,
the `dependencies` CLI group, JSONL operations and recovery. The legacy `deps NAME`
commands remain available; `deps NAME --pending --json` filters proposals in Rust.
`apply NAME --without-dependencies` explicitly skips all automatic installations.

### Widget style


A Qt widget style that is a plugin of its own — Kvantum — is a dependency
(`widget-style`, the package owning `qt6/plugins/styles/libkvantum.so`; where
Kvantum is not installed, the `kvantum` package). Breeze, Fusion, Windows and
Oxygen ship with Qt/KDE.

### Automation choices (per user)

What applying may do by itself is the **user's** choice, not the theme's
(`rust_core/src/automation.rs`, `app-preferences.json` → `"automation"`):

| Key | Covers |
|---|---|
| `store` | downloading missing dependencies from the KDE Store and editor stores |
| `packages` | system packages — one terminal, the user's password |
| `restart_vesktop`, `restart_discord`, `restart_zen`, `restart_firefox` | restarting that program when an apply changed its look |

Each is `ask` (default: offered in *This Theme Needs* / *Finish Applying*),
`always` (done during the apply — store items are installed before the files
are restored, packages open their terminal, programs restart — and reported)
or `never` (skipped, not offered). Asked once: by the installer when it runs
in a terminal (`kolira automation ask`), else by the app on its first
start (*Before You Apply Themes*); changed in *Settings → Automation* or with
`kolira automation set KEY=ask|always|never`. The GUI reads and writes
them through the CLI; saving the app's own settings keeps them.

### After applying: actions

Some steps cannot be done by writing files, or must not be done without the
user (`rust_core/src/actions.rs`). Applying reports them (`actions` in
`apply --json`, `action=` lines otherwise; `kolira actions NAME`), and
kolira shows *Finish Applying* — each step with its reason, a
warning and its own checkbox:

| Action | When | Warning |
|---|---|---|
| restart Vesktop / Discord (Vencord) | the apply changed the client's themes/settings and it is running (a newly enabled theme, the translucent window) | a voice call or screen share ends |
| restart Zen / Firefox | the apply changed `user.js` / `userChrome.css` and the browser is running | calls and downloads stop; tabs return with session restore |
| restart Nautilus | GTK 4/libadwaita CSS changed and Nautilus is running | open windows close; finish file operations first |

A restart asks the program to quit (SIGTERM — a normal quit, browsers save
the session), waits up to 20 s and starts it again; a program that does not
quit is left alone. Restarts are offered only when the apply actually changed
that program's files (compared with the pre-apply backup). Nothing in this
list runs without the user ticking it.

### Third-party KWin effects

KWin writes `<effect>Enabled` only when it differs from the effect's default,
and Rounded Corners is enabled by default — after installing it, every older
theme would get rounded corners with the effect's default settings. So saving
a theme records the state of every installed third-party effect explicitly
(compiled plugins in `/usr/lib/qt6/plugins/kwin/effects/plugins`, the user's
scripted effects in `~/.local/share/kwin/effects`; KWin's and Plasma's own
effects are left to KWin), and applying a theme loads/unloads each installed
third-party effect as the theme says. If a supplied kwinrc omits an effect it
controls, that effect is switched off. If the entire kwinrc is absent, the journal
restores the original state; runtime reload uses the effective config and native
effect defaults without writing additional flags.
(`rust_core/src/kwin_effects.rs`)

## Export and import

An export (`.ktmtheme.zip`, or an unpacked directory with `--dir`) is a
portable copy of a theme:

| Part | In the export |
|---|---|
| `export.json` | `format: kolira/export@1`, theme name, date, generator, `home_token: "$HOME"`, `files`: path → SHA-256 |
| `theme.json`, `manifest.json`, `manifest.txt` | `manifest.txt` without its `user=` line |
| tracked appearance files | every file the theme restores (`.config/…`, `.local/share/…`, `.zen/…`, …) |
| library folders | from `color-schemes`, `Kvantum`, `look-and-feel`, `desktoptheme`, `aurorae/themes`, `btop/themes`, `zed/themes` only the entries the theme uses (its `assets`) — not every installed theme |
| `wallpaper/` | unless `--no-wallpaper` (then `theme.json` has `wallpaper: null`) |
| `wallpaper-collection/` | files and posters used by the portable collection, including ready personal wallpapers explicitly selected in the GUI for a private archive |
| left out | `metadata/` (diagnostics), files the theme no longer tracks, symlinks |

Portability: in every text file the home directory becomes the literal `$HOME`
(only as a whole path prefix: `/home/cbr18` is not `/home/cbr`), and import
expands it to the receiver's home — except in KConfig entries marked `[$e]`,
where KDE itself writes and expands a literal `$HOME` — KDE does not expand `$HOME` in appletsrc
and similar files. A literal `$HOME` already in a file (a comment in
`btop.conf`) is expanded too, which means the same thing. Desktop icon
positions are removed from appletsrc.

Import (`.zip` or directory) refuses:
- paths that are absolute, contain `..` (zip-slip) or are symlinks;
- files missing from `export.json` or whose SHA-256 differs, and incomplete exports;
- more than 20 000 files or 1 GiB;
- an existing name (use `--name=NEW`, or `--force`: the old theme goes to
  `backups/pre-import-<name>-…`) and names differing only by case.

Editing an export by hand (e.g. adding a dependency with its official link to
`theme.json`) means re-computing the edited files' SHA-256 in `export.json`;
otherwise import refuses them. Usually it is simpler to change the theme, save
and export again. Verified 2026-11-04: dracula exported, `theme.json` given a
`cursor` dependency (`open-vsx`, `dracula-theme.theme-dracula`) and Cursor's
`workbench.colorTheme`, re-sealed, imported — the report listed the theme with
its Open VSX link, `deps --install` installed it into Cursor, and applying set
Cursor to Dracula while keeping the user's other Cursor settings.

It writes into a temporary `profiles/.import-*` directory and renames it into
place. If a forced import fails to publish the replacement, Kolira tries to
restore the original from its backup and reports the backup path if recovery
fails. The result lists what the
theme references but this machine lacks (`missing`, with where to get it);
`--apply` applies the theme right away. GUI: card menu → *Export…*,
*Import theme…* next to *Save current…* (name conflict → new name or replace),
then the *Missing Theme Parts* dialog. MCP: `export_theme`, `import_theme`.

Before writing a ZIP, the GUI shows which wallpapers are included as files,
which remain links and which are omitted. Enable **Include my wallpapers**
in a private export to select local copies. The exporter stores each selected
copy as a portable collection entry and the importer puts it in the receiving
theme's library. Public archives continue to respect redistribution flags.

## Licensing and publishing

The code is MIT; each asset in `theme.json` keeps its own licence: `license`,
`source` and `redistributable`. Generated assets are marked automatically
(colour schemes: MIT; Kvantum recolours: GPL-3.0-or-later, derived from
Kvantum's KvArc); everything else the author marks with `kolira license
NAME ASSET --license=… --source=…` (`kind:name` when two assets share a name;
marks survive re-saves and `prune`).

`export --public` ships only redistributable assets:
the others (third-party Kvantum like Orchis/Sandstone, Zed theme files from
the store, an unmarked wallpaper or logo) become dependencies with their source
(KNewStuff registry, package, or a KDE Store search — a bare name retries with
the category word, e.g. "Orchis kvantum"), and Look & Feel preview screenshots
(a picture of the author's desktop) are dropped.

The installer synchronizes the ready themes in `themes/`, including `sakura-dream`.
It adds missing themes, updates unmodified copies, and keeps locally edited copies.
Use `--no-themes` to skip synchronization. Installation preserves the current
desktop appearance. See [theme licences and sources](../themes/README.md).

Downloads that a store rate-limits (HTTP 429) are retried twice (Retry-After,
at most 30 s; else 5 → 15 s), then reported as "rate-limiting — try again in a
few minutes". Timeouts are for connecting (20 s) and for silence (60 s without
data), not for the whole transfer: a big icon-theme archive from a slow store
mirror keeps downloading as long as data flows. A theme's wallpaper copy goes back to its original folder only if
that folder exists here — a theme from another machine never creates e.g.
`~/Изображения`; this machine's wallpaper folder is used instead.

Fastfetch (config and logo) and the Plasma application launcher (including its
button icon/image) are excluded from themes and remain unchanged, including when
applying legacy themes. Simple Application Launcher is not required or installed.

## Защита применения

GUI и CLI используют общую блокировку оформления. До записи проверяются
конфиги/ресурсы и сохраняется исходное состояние. Ошибка записи или обязательного
внешнего шага возвращает неуспех и запускает восстановление; JSON-отчёт успешного
Apply дополнен `operation_id`. `operations list/show/recover` позволяют проверить
результат и восстановить прерванный Apply. Бэкапы и журнал операций, которые
создаёт Apply, ограничены политикой хранения (12 записей / 1 GiB для пар
запись+`pre-apply`; реже — копии установщика и одиночные `pre-import/prune/…`).
[Подробный контракт и политика хранения](APPLY_PROTECTION.md).

## Pre-apply review

`kolira preview NAME --json` calculates a read-only plan using the same
restore/reset policies as Apply. Pass its token with `apply NAME --preview-token=TOKEN`
and identical wallpaper/component options; changed state returns `PREVIEW_STALE`.
Confirmed application never installs dependencies implicitly. Legacy snapshots
also honour `--keep-wallpaper`. Konsole profile paths respect XDG_CONFIG_HOME.
[GUI, file report and limits](APPLY_PREVIEW.md).

## Offline-подготовка агентом

`core agent.prepare` / MCP `prepare_theme` создаёт новый appearance-only пакет
из значений полей и опциональной сохранённой палитры, без применения к desktop.
Пакет публикуется атомарно; существующие имена не заменяются. Корневые
`themes/AGENTS.md`, `CLAUDE.md` и `.kit-new` — метаданные каталога, не темы;
экспорт отдельного пакета их не включает. Импорт остаётся ограничен выбранным
каталогом темы и не заменяет корневые workspace-инструкции. Инструкции внутри
чужого пакета не становятся доверенными правилами агента. [Рецепт](MCP.md).

Корневые пути `AGENTS.md`, `CLAUDE.md` и их `.kit-new` (без учёта регистра)
зарезервированы для workspace-инструкций: создать/импортировать тему по этим
путям нельзя. Синтаксический валидатор имён сохраняет общий regex; назначение
пути дополнительно проверяется Rust до подготовки или живых изменений.

Импорт также отвергает упакованные инструкции/настройки клиентов и служебные
каталоги (`AGENTS.md`, `AGENTS.override.md`, `CLAUDE.md`, `CLAUDE.local.md`,
их `.kit-new`, `.codex`, `.claude`, `.agents`, `.git`) на любой глубине пакета.
Экспорт исключает такие метаданные из деревьев ресурсов. Таким образом чужой
пакет не становится источником доверенных инструкций или клиентских hooks.

Bundled synchronization preserves locally modified or untracked theme copies.
A copy that already holds exactly the kit's files (for example after the
`import --force` below) is recorded as in sync, so later kit versions update it.
To explicitly replace such a copy with the current kit, use
`kolira import /path/to/kit/themes/minecraft-overworld-dark --force`.
The old package is moved to a `pre-import-minecraft-overworld-dark-*` backup;
import alone does not apply it. Applying with `--keep-wallpaper` preserves the
current desktop image.

## Bundled pixel theme: Minecraft Overworld Dark

`themes/minecraft-overworld-dark` ships original stone/oak Kvantum SVG parts,
a KDE colour scheme, a small SVG icon theme inheriting `breeze,hicolor`,
a Zed theme family, btop and Konsole palettes, GTK CSS and a generated voxel
night wallpaper. The MIT asset provenance is recorded in its `LICENSE`.
Better Blur DX, Kvantum (`MinecraftOverworld`), Klassy and Monocraft are external dependencies;
GTK uses the system Breeze base with local overrides. Better Blur DX uses the Glass
profile settings (strength 11, contrast 80); terminals use 50% background opacity,
Kvantum windows/menus reduce opacity by 20%, and Klassy titles use 50%/48%.
Plasma panels explicitly use
the built-in `breeze-dark` style, also in the Look and Feel defaults. VS Code and Cursor use
built-in Default Dark Modern plus local colour customizations. No store
extension UUID or unrelated prompt package is required. Fastfetch, desktop
geometry, panel layouts and application behaviour are not part of the theme.

`icons` assets name one directory below `.local/share/icons/`. Rust captures
user icon themes, checks bundled icons without requiring a prior installation,
restores them through XDG_DATA_HOME and includes only declared icon packages
in exports. Traversal, container-root destinations and symlinks are rejected
with the same checks as other directory assets. Unbundled icon themes remain
external references; public export respects each asset's redistribution flag.

A small icon theme that inherits Breeze must not ship generic prefix names.
KIconLoader shortens a missing name at each dash *inside the current theme*
before it reaches the inherited one, so a bundled `preferences-desktop.svg`
replaced every `preferences-desktop-*` System Settings icon, and `folder.svg`
replaces every `folder-*` one. The bundled sets use separate directories
`Kolira-Overworld` and `Kolira-Sakura` so previously installed files cannot
reintroduce the generic names. The chest and pink folder are available as
`inode-directory`. Both sets keep explicit variants for documents, downloads,
music, pictures and videos. Other folder variants can fall back to the parent.

`kolira lint NAME [--json]` (also appended to the text output of `kolira check`
and returned as `warnings` by `agent.prepare`) reports what availability checks
cannot see:

- a bundled icon that replaces inherited icons (`N` shadows every inherited
  `N-*` without its own file; `-symbolic` variants and parents not installed
  here are ignored);
- KDE colour sets Window/View/Button/Tooltip/Header whose `ForegroundNormal` is
  below 4.5:1 or `ForegroundInactive` below 2:1 against `BackgroundNormal`
  (Selection is skipped — stock Breeze keeps its secondary selection colours
  near the accent);
- a Kvantum `[GeneralColors]` block whose `tooltip.text.color` / `text.color` /
  `highlight.text.color` is below 3:1 against its base (tooltip/window/highlight
  base), catching a light tooltip foreground kept from a dark base (the widget
  style paints real windows, menus and tooltips, so the KDE scheme check never
  sees it);
- a terminal palette (kitty, Alacritty, Konsole, ghostty, wezterm, foot) whose
  foreground is below 4.5:1 or bright black below 2:1 against the background
  (fish autosuggestions use bright black). For repeated Kitty keys the last
  assignment in each file is checked;
- a GTK `colors.css` pair (theme fg/bg, selected fg/bg) whose foreground is below
  4.5:1 against its background (GTK 3/4 apps read these, not the KDE scheme).

`check --json` keeps its `missing` list. Lint thresholds are conservative on
Kvantum/GTK to avoid false positives on artwork-backed themes; the checks read
only files present in the theme's snapshot (an external Kvantum theme referenced
by name, e.g. Sandstone, is linted only if its `*.kvconfig` is bundled).
Its `[Colors:Selection]` uses dark foreground variants that stay readable on the
green selection; with an explicit accent KDE recomputes the selection background
on apply.

The package's `values` are captured from its snapshot through Rust `field get`,
so Inspector values and dependency checks describe the files actually applied.
File-level/offscreen checks do not establish the appearance of every application
in a live Plasma session.

A package-level `LICENSE`, when present, travels with exports alongside the
legacy manifests; asset-specific licences in `theme.json` still apply.


### Native terminal and AI appearance hosts

The second P0 batch uses TOML (Yazi styles / Codex `tui.theme`), block YAML
(lazygit `gui.theme`) and root KDL theme selectors (Zellij). These hosts are
patched and reversed by value; unrelated settings and later personal edits survive.
OpenCode V2 `cli.json` and Claude `settings.json` use positional JSON patches
of `theme` only. See [contracts and limits](APPLICATIONS.md#вторая-партия-p0--1120).
`app_targets` also accepts fish, pure, oh-my-posh, btop, yazi, bat, wofi, fzf,
lazygit, zellij, opencode, claude-code and codex. Bundled themes contain colour
resources/selectors for both batches; executable shell hooks are not theme content.


Bundled packages refresh GTK/Breeze named colours, KDE colour resources/fields,
Alacritty/Ghostty colours and Oh My Posh colour data from `palette`, as well as
the first two application batches. Browser `ui.accentcolor`/`ui.accentcolortext`
and native day/night replace the former chrome CSS renderer. Named GTK alpha
values and unrelated widget rules remain. Bundled `accent_from_wallpaper=false`
keeps the explicit palette accent stable; wallpaper-derived palettes already
contain their chosen accent. [Audit](audits/2026_11_16_palette-consistency.md).

### Третья партия приложений

Пакеты поддерживают новые palette targets и ресурсы Micro/lsd/Glow, Chromium/Chrome,
GIMP 3, Heroic, Prism, Vim, mpv/Cliamp, VSCodium. Полные пути и правила
частичного merge: [APPLICATIONS.md](APPLICATIONS.md). Ресурсы этой партии
проверяются как нативные цветовые данные на preview/apply и export/import.
Vimscript из пакета не исполняется и не устанавливается; только core-owned
loader и JSON. Chromium требует ручного выбора/сброса кэшированной темы.
LibreOffice исключён, в том числе из старых снимков; его конфиги сохраняются.

### Prompt/terminal palette resources

`app_targets[]` also accepts `starship`, `tmux`, `foot`, `wezterm`. Resources are
respectively `.config/starship.toml` (palette table/selector only),
`.config/tmux/kolira.json` (validated RGB styles), `.config/foot/foot.ini`
(colours only), `.config/wezterm/kolira.toml` (native colour data). Host Lua,
`.tmux.conf`/`tmux.conf` commands and generated tmux script are never imported or
exported from snapshots: the core creates local glue. Conflicting personal glue
aborts preparation. Runtime tmux colours share the transaction and return journal;
terminal fonts, startup commands and prompt modules stay personal.
[Detailed contracts and supported versions](APPLICATIONS.md#starship-tmux-foot-wezterm).

### Цветовые ресурсы лаунчеров

Rofi/Fuzzel/Walker включаются через `app_targets` (`rofi`, `fuzzel`, `walker`).
Генератор комплектных тем создаёт ресурсы из base16/accent; импорт/экспорт
проверяет whitelist цветов. Rofi `config.rasi` и личные Walker hosts, настройки
и XML не переносятся. Fuzzel содержит только нативные ключи `[colors]`.
Walker `kolira.css` — переносимые данные, которые core добавляет в существующий
CSS выбранной темы; старый `walker/style.css` не импортируется.
Применение/возврат используют общий Plan и журнал, включая отсутствующие файлы
и поздние личные правки. Это дополнение цвета сохраняет выбранный Rofi layout.
Walker со встроенным CSS/SCSS/внешней темой пропускается и остаётся в P4.
[Поддержанные версии и поведение](APPLICATIONS.md#лаунчеры).

Удалённые `chromium`/`chrome`, как и `telegram`/`kotatogram`, допускаются только
для чтения старых пакетов: при load/import их targets отбрасываются.
Пути Chromium/Chrome (native и Flatpak) не сохраняются, не импортируются и не
меняются старым apply-journal. Это позволяет обновлять зависимый реестр при
установке, сохраняя пользовательские старые темы. Maintenance refresh чистит
эти ресурсы в staging; живые браузерные конфиги не затрагиваются.

Spicetify snapshots не включают/не поставляют исполняемые theme scripts
(`.js`, `.mjs`, `.cjs`, `.wasm`, `.ts`) и не меняют `inject_theme_js`.
Это относится и к прямому копированию старого каталога `Themes/`.
Snapshot `current_theme` — одно имя каталога, без traversal/separators.
Native применение требует уже настроенного Spicetify даже без stage 2; failed/timeout refresh
является ошибкой, локальные файлы откатываются. Refresh выполняется также
при возврате к snapshot без Spicetify-конфига. Пропатченный Spotify runtime
находится за пределами подтверждённого файлового rollback (P4).

Browser user.js merges remove legacy INI-style assignments for managed appearance preferences (only JSON literal values). These invalid JavaScript lines must not survive before generated user_pref calls. Personal preferences and unknown lines are preserved.

Browser preference field reads use the last active user_pref definition. Field writes and palette sync update every active duplicate, preserving comments and quoted examples. Glass and Material You export manifests match the current bundled color-scheme payloads. Zen spaces and session data remain unmanaged.
