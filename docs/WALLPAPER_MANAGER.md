# Wallpaper Manager v1

Kolira keeps wallpaper collections per theme. Each collection can combine images
and videos from the theme package, existing local files and HTTPS downloads.
The Wallpapers page opens the active theme by default. You can edit other
collections there and apply items from the active theme. Changes to a
collection take effect on the desktop only when you apply an item or its theme.

An open Add dialog belongs to its original collection. If a background refresh
switches the active collection, reopen the dialog before adding an item.
A background download clears the initial startup error once it starts or
a local copy becomes available.

## Files and downloads

| Location | Contents |
| --- | --- |
| `$XDG_DATA_HOME/wallpapers/Kolira` | Shared wallpaper library, scanned recursively in All |
| `$XDG_DATA_HOME/wallpapers/Kolira/<theme>/` | Bundled and added photos, plus any user subfolders |
| `$XDG_DATA_HOME/wallpapers/Kolira/<theme>/default/` | The theme's default wallpaper |
| `$XDG_DATA_HOME/wallpapers/Kolira/<theme>/download/` | Images downloaded for the theme |
| `$XDG_DATA_HOME/wallpapers/Kolira/<theme>/video/` | Bundled and added videos |
| `$XDG_DATA_HOME/wallpapers/Kolira/<theme>/video/download/` | Videos downloaded for the theme |
| `$XDG_CONFIG_HOME/kolira/wallpaper-catalogs` | User additions, hidden bundled entries, and user defaults |
| `$XDG_CONFIG_HOME/kolira/wallpaper-selections` | Last explicit selection and its display settings for each theme |
| `$XDG_DATA_HOME/kolira-wallpapers/downloads` | Download job state and media retained from older installations |
| `$XDG_DATA_HOME/kolira-wallpapers/assets` | Stable copies of applied bundle files, used across theme updates and recovery |
| `$XDG_CACHE_HOME/kolira/video-posters` | Generated JPEG previews for videos |

Import, Save and bundled synchronization copy available wallpapers into the
theme's library folder. Adding a local file copies it into the theme and keeps
the original. Kolira discovers new files in the theme folder and its
subfolders. **Theme** and **All** resolve existing catalog entries to the
same library files. Use `kolira wallpaper sync-library` to copy media already
available to an older installation. Historical files can stay in their
previous locations for rollback.

The library uses the installed theme folder's name, including after a folder
rename. If a library copy fails after Save, Capture Live, Clone or Import,
the theme stays installed. The CLI prints the error and the command to retry
the copy with `kolira wallpaper sync-library THEME`.

**Open theme folder** opens the selected theme's library folder. While
**Wallpapers** is visible, the gallery refreshes after changes to files in
the folder or its subfolders. **Add link…** takes a direct HTTPS URL and an
optional title, then starts the regular download. An HTML response is
reported as a web page instead of being saved as a wallpaper.

The GUI lists unavailable sources under **Wallpaper errors** for the selected
theme, including invalid URLs, missing files and failed downloads.
Collection actions become available after the selected collection loads.
If Kolira saves a remote link and the initial download cannot start,
the link remains in the collection and **Retry** starts the download
for that entry. A complete local copy keeps its card available. Failed downloads
can be retried from the error list. Opening the page uses known download state and does not wait for
the links to be checked. Broken wallpaper entries in an installed manifest
do not prevent the other entries from appearing in the GUI or in
`kolira wallpaper list`. The CLI catalogue includes an `errors` array for
invalid entries. Theme import and `kolira check THEME` validate the complete
manifest.

Download writes a hidden temporary file in the target folder and publishes the
complete verified media there, including remote defaults under `default/`.
Wallpaper Next and Previous use the ready image
cards of the active theme in **Theme** order. They step relative to the
primary screen's current wallpaper or the saved selection when the current
wallpaper is outside the collection. Each change remembers the chosen image
for the active theme and supports History and Undo. An explicit
`WALLPAPER_DIR` still uses the legacy directory flow.

To move from the old Pictures wallpaper folder, run `kolira wallpaper migrate`
to inspect the mapping and `kolira wallpaper migrate --apply` to copy files
and update live references. Existing identical files are reused. Originals
and existing restoration snapshots are kept. Once Quick Switch is active,
`kolira wallpaper release-picker` can release the old Win+X assignment.

To move Kolira's earlier XDG library at `$XDG_DATA_HOME/wallpaper/Kolira` or
loose files from `$XDG_DATA_HOME/wallpapers`, preview the transfer with
`kolira wallpaper migrate-library`, then run it with `--apply`. The transfer
preserves the theme subfolders and rewrites active wallpaper references,
catalog entries and download records. Migration keeps the source files so
previous rollback snapshots and other wallpaper managers can still use them.

Download starts on request, and the visible remote photos of the active theme are also
prefetched in the background (GUI and Wallpaper Quick Switch) so they become
ready without an explicit Download; videos are never prefetched. A short-lived
Rust worker reports bytes received and total size when available. It follows a
bounded number of HTTPS redirects to public addresses, caps media at 1 GiB,
checks the format and any declared size and SHA-256, then publishes the file
atomically. Kolira honours `network_enabled` and `KTM_OFFLINE=1` for downloads;
prefetch is best-effort and stays silent when offline. Local media works offline.
Cancel stops the worker after its current network read or timeout. Retry starts
a new transfer. The cache does not evict files automatically. Removing a cached
copy leaves the catalog entry and protects files referenced by Plasma, the
apply journal or retained restoration snapshots.

## Video posters

The Wallpapers page and Wallpaper Quick Switch use the poster supplied by the
theme when one is available. For a local, bundled or downloaded video without
a poster, a Rust background worker uses FFmpeg to extract a frame and caches
the JPEG at up to 720 pixels on its longest side. Cards update as frames become
available and keep the current selection. Replacing or modifying the
video causes a new poster to be generated. Generated posters stay in the local
cache and are omitted from theme exports.

FFmpeg is optional. A video without a supplied poster keeps its generic
preview when the media is unavailable or frame extraction fails. Opening a
collection does not download videos to generate posters. The video preview
dialog adjusts the playback area to the available window space and releases
the player when closed.

## Providers and switching

The provider registry maps media types to installed Plasma wallpaper adapters.
Plasma Image exposes crop, fit, stretch, tiling and centring. Smart Video
Wallpaper Reborn exposes crop, fit and stretch. Its additional playback,
hardware decoding and power settings are available in Plasma's wallpaper
configuration. Kolira discovers the optional provider and lists its AUR
package in Dependencies for explicit installation.

The audited provider version is v2.17.0. Its source package contains GPLv2
and the plugin metadata says GPLv2+. The AUR listing uses GPL3 as its
package label. [Upstream metadata](https://github.com/luisbocanegra/plasma-smart-video-wallpaper-reborn/blob/v2.17.0/package/metadata.json) · [AUR package](https://aur.archlinux.org/packages/plasma6-wallpapers-smart-video-wallpaper-reborn)

The application uses one selection on every connected screen of the current
activity, verifies each resulting Plasma configuration and records the
operation in History. Recovery restores the wallpaper settings from the
operation's preceding state. When Plasma confirms the change live while the
active provider's saved values lag, Kolira synchronizes those values through
KConfig. A display disconnected during a later wallpaper change keeps its
previous wallpaper when it returns. Different selections per screen, playlists and
the future Kolira renderer are separate work.

On theme Apply, Kolira tries the user's last successful visible selection,
then the user's default, then the package default. Video starts automatically
after the user has explicitly applied that same video entry and source.
The legacy `wallpaper` entry can supply a
static fallback. A selection which needs a download, a provider or consent
keeps the current wallpaper when no local fallback is available, and Apply
reports the reason. A partial theme without any wallpaper selection retains
the usual rollback to baseline. `--keep-wallpaper` preserves the current
wallpaper. Preview and Apply use the same selector.

Wallpaper Quick Switch opens on **Theme**. Use **All** to include files in
the shared library and locally ready entries from other themes. Identical
files share a card. Applying from All changes the desktop wallpaper through
the same history and recovery flow while retaining each theme's saved
selection and default. The overlay accepts `Shift+Tab` to change scope, `Tab` to change type,
arrows to select, Enter to act and Esc to close. An empty search result disables
actions on the previous wallpaper. Pointer input follows the visible card
outline, and the Border glow setting controls the selected card highlight. It lists only items that can be
applied right now — the media is available locally and a provider is installed;
not-downloaded or provider-less items stay in the full GUI. The launcher is
`kolira-quick-switch --wallpapers`. `Meta+Shift+K` is assigned on install in
Plasma when available. Kolira checks that KGlobalAccel has activated the action
for physical keyboard input. If another action owns it, Wallpaper Quick Switch
stays unassigned and offers binding in Settings.

Confirming a wallpaper hides the picker on every screen before Rust starts
applying the selection. Plasma Image fades between stills on the desktop with
the system animation setting. Transitions involving video depend on the
wallpaper provider. The picker returns with the error if the operation fails.

## Portable format

`wallpaper_collection` is optional in `kolira/theme@2`. A typical remote entry
looks like this.

```json
{
  "wallpaper_collection": {
    "items": [
      {
        "id": "clouds-transformation",
        "title": "Clouds transformation",
        "type": "video",
        "source": {
          "kind": "remote",
          "url": "https://upload.wikimedia.org/wikipedia/commons/7/73/Clouds_transformation.webm",
          "size": 478343,
          "sha256": "e05df6f8fb46ade2961f88fbb1c105c26c8152513ef3370bf81c91d31dc94bb9"
        },
        "preview": "wallpaper-collection/clouds.jpg",
        "metadata": {
          "author": "Igor da Bari",
          "license": "CC-BY-4.0",
          "original_url": "https://commons.wikimedia.org/wiki/File:Clouds_transformation.webm",
          "attribution": "Resized frame from the original video",
          "width": 1920,
          "height": 1080,
          "duration_ms": 17066,
          "preview_redistributable": true
        }
      }
    ]
  }
}
```

Use distinct, stable IDs and optionally set `default_id`. The reserved IDs
`legacy-wallpaper` and the prefix `user-` are used by Kolira. A bundled
source is `{"kind":"bundled","path":"wallpaper-collection/example.png"}`.
Bundled media and posters are regular files under `wallpaper-collection/`.
Supported file formats are JPG, PNG, WebP, BMP, MP4, WebM, MKV and MOV.
Metadata, declared remote size and SHA-256 are optional. Kolira's bundled
remote entries provide SHA-256. The managed provider accepts typed settings
from the user. Portable snapshots omit raw Smart Video wallpaper settings.

Private export includes declared portable media. Public export includes only
bundled media marked `redistributable` and posters marked
`preview_redistributable`. Set these flags only when the resource's licence
allows redistribution. Both export modes preserve remote sources.
`export --no-wallpaper` omits the collection and its resources. The GUI
previews files, links and omissions and can include selected personal
wallpapers as bundled files in private archives. Theme updates preserve user
additions in a separate file. Retain item IDs across updates so hidden entries
and selections keep their meaning.

## Bundled collections

Every packaged theme ships a `wallpaper_collection` and a default image in
`wallpaper/`. The default has its own catalog card. Bundled collection images
live in `wallpaper-collection/` and are available offline. Remote images
prefetch for visible entries of the active theme, and remote videos download on request. Each
remote entry pins its byte size and SHA-256. The catalog records original URLs
and known attribution. Images with unverified redistribution rights are
available through their original hosts.

| Theme | Wallpapers alongside the default |
|---|---|
| `asuka-eva2` | — |
| `dracula` | Lone Tree Twilight |
| `everforest` | Four dark forest stills and the Forest Steps link |
| `frutiger-aero-light` | Majestic Hilltop Tree |
| `glass` | Saturn eclipse mosaic |
| `material-you` | A blue gradient and a sunset photo |
| `minecraft-overworld-dark` | — |
| `Paper` | Three watercolours and Sakura Ink |
| `sakura-dream` | Pink cherry blossom in Bemmel, Pastel Train Goodbye, Kawaii Geisha Girl, and the Pastel Waves link |

Several illustrations ship under CC0. [StockCake license](https://stockcake.com/info/license)

## CLI

```text
kolira wallpaper library-dir
kolira wallpaper library
kolira wallpaper sync-library [THEME]
kolira wallpaper apply-library ID
kolira wallpaper migrate [--apply]
kolira wallpaper migrate-library [--apply]
kolira wallpaper release-picker
kolira wallpaper list [THEME]
kolira wallpaper providers
kolira wallpaper current --json
kolira wallpaper add THEME <image|video> TITLE FILE_OR_HTTPS_URL
kolira wallpaper <remove|hide|show> THEME ID
kolira wallpaper default THEME [ID]
kolira wallpaper download THEME ID
kolira wallpaper prefetch [THEME]
kolira wallpaper cancel JOB_ID
kolira wallpaper jobs
kolira wallpaper cache list
kolira wallpaper cache remove JOB_ID
kolira wallpaper apply THEME ID [--scaling=MODE]
```

Catalog and job operations use JSON. The existing textual
`kolira wallpaper dir` and `kolira wallpaper current` remain available.
GUI, the overlay and CLI use the same Rust operations via `kolira core`.
