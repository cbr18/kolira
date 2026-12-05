//! Compiled-in adapters for the Plasma wallpaper providers supported by Kolira.

use std::path::Path;
use std::process::Command;

use anyhow::{ensure, Context, Result};
use serde::Serialize;
use serde_json::{json, Value};

use super::catalog::Kind;
use super::{image_url, DesktopWallpaper, IMAGE_PLUGIN, VIDEO_PLUGIN};
use crate::{deps::Dependency, paths};

const VIDEO_PACKAGE: &str = "plasma6-wallpapers-smart-video-wallpaper-reborn";
const IMAGE_MODES: &[(&str, i32)] = &[
    ("crop", 2),
    ("fit", 1),
    ("stretch", 0),
    ("tile", 3),
    ("tile_vertically", 4),
    ("tile_horizontally", 5),
    ("center", 6),
];
const VIDEO_MODES: &[(&str, i32)] = &[("crop", 2), ("fit", 1), ("stretch", 0)];

fn fill_mode(modes: &[(&str, i32)], scaling: Option<&str>) -> Result<Option<i32>> {
    scaling
        .map(|value| {
            modes
                .iter()
                .find(|(name, _)| *name == value)
                .map(|(_, mode)| *mode)
                .context("Unsupported wallpaper scaling")
        })
        .transpose()
}

#[derive(Serialize)]
pub struct Info {
    id: &'static str,
    name: &'static str,
    types: &'static [Kind],
    pub(crate) available: bool,
    dependency: Option<Dependency>,
    capabilities: Value,
}

impl Info {
    pub(crate) fn supports(&self, kind: Kind) -> bool {
        self.available && self.types.contains(&kind)
    }
}

pub(crate) trait Provider: Sync {
    fn info(&self) -> Info;
    fn selection(&self, path: &Path, scaling: Option<&str>) -> Result<DesktopWallpaper>;
    fn displayed_path(&self, observed: &DesktopWallpaper) -> Option<String>;
}

struct Image;
struct Video;
static PROVIDERS: &[&dyn Provider] = &[&Image, &Video];

pub fn list() -> Vec<Info> {
    PROVIDERS.iter().map(|provider| provider.info()).collect()
}

pub(crate) fn for_kind(kind: Kind) -> Result<&'static dyn Provider> {
    PROVIDERS
        .iter()
        .copied()
        .find(|provider| provider.info().supports(kind))
        .context("No compatible wallpaper provider is available")
}

pub(crate) fn displayed_path(observed: &DesktopWallpaper) -> Option<String> {
    PROVIDERS
        .iter()
        .find_map(|provider| provider.displayed_path(observed))
}

pub(crate) fn referenced_paths(observed: &DesktopWallpaper) -> Vec<String> {
    if observed.plugin != VIDEO_PLUGIN {
        return displayed_path(observed).into_iter().collect();
    }
    observed
        .video_urls
        .as_deref()
        .and_then(|raw| serde_json::from_str::<Vec<Value>>(raw).ok())
        .unwrap_or_default()
        .iter()
        .filter_map(|video| video["filename"].as_str())
        .filter(|url| url.starts_with("file://"))
        .map(super::image_path)
        .collect()
}

pub(crate) fn video_dependency() -> Dependency {
    Dependency {
        kind: "wallpaper-plugin".into(),
        name: VIDEO_PLUGIN.into(),
        title: "Smart Video Wallpaper Reborn".into(),
        source: "aur".into(),
        id: VIDEO_PACKAGE.into(),
        url: format!("https://aur.archlinux.org/packages/{VIDEO_PACKAGE}"),
        exact: true,
        optional: true,
    }
}

fn plugin_installed(plugin: &str) -> bool {
    crate::deps::roots("wallpaper-plugin").iter().any(|root| {
        let dir = root.join(plugin);
        let metadata = std::fs::read(dir.join("metadata.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        metadata.is_some_and(|value| value["KPlugin"]["Id"] == plugin)
            && dir.join("contents/ui/main.qml").is_file()
    })
}

impl Provider for Image {
    fn info(&self) -> Info {
        Info {
            id: "plasma-image",
            name: "Plasma Image",
            types: &[Kind::Image],
            available: crate::field::no_apply() || plugin_installed(IMAGE_PLUGIN),
            dependency: None,
            capabilities: json!({"scaling": IMAGE_MODES.iter().map(|(name, _)| name).collect::<Vec<_>>() }),
        }
    }

    fn selection(&self, path: &Path, scaling: Option<&str>) -> Result<DesktopWallpaper> {
        let fill_mode = fill_mode(IMAGE_MODES, scaling)?;
        let image = super::draft_image(path.to_str().context("Invalid wallpaper path")?)?;
        Ok(DesktopWallpaper {
            plugin: IMAGE_PLUGIN.into(),
            image: Some(image_url(&image)),
            fill_mode,
            video_urls: None,
            screen: None,
        })
    }

    fn displayed_path(&self, observed: &DesktopWallpaper) -> Option<String> {
        (observed.plugin == IMAGE_PLUGIN)
            .then(|| observed.image_path())
            .flatten()
    }
}

impl Provider for Video {
    fn info(&self) -> Info {
        Info {
            id: "smart-video-wallpaper-reborn",
            name: "Smart Video Wallpaper Reborn",
            types: &[Kind::Video],
            available: plugin_installed(VIDEO_PLUGIN),
            dependency: Some(video_dependency()),
            capabilities: json!({"scaling": VIDEO_MODES.iter().map(|(name, _)| name).collect::<Vec<_>>() }),
        }
    }

    fn selection(&self, path: &Path, scaling: Option<&str>) -> Result<DesktopWallpaper> {
        let fill_mode = fill_mode(VIDEO_MODES, scaling)?;
        let file = super::draft_image(path.to_str().context("Invalid wallpaper path")?)?;
        let video = json!([{
            "filename": image_url(&file), "enabled": true, "duration": 0,
            "customDuration": 0, "playbackRate": 0, "loop": false,
        }]);
        Ok(DesktopWallpaper {
            plugin: VIDEO_PLUGIN.into(),
            image: None,
            fill_mode,
            video_urls: Some(video.to_string()),
            screen: None,
        })
    }

    fn displayed_path(&self, observed: &DesktopWallpaper) -> Option<String> {
        if observed.plugin != VIDEO_PLUGIN {
            return None;
        }
        let videos: Vec<Value> = serde_json::from_str(observed.video_urls.as_deref()?).ok()?;
        let [video] = videos.as_slice() else {
            return None;
        };
        if video["enabled"] != true {
            return None;
        }
        let file = video["filename"].as_str()?;
        file.starts_with("file://").then(|| super::image_path(file))
    }
}

pub(crate) fn set_wallpaper(screen: u32, wallpaper: &DesktopWallpaper) -> Result<()> {
    let mut command = Command::new("busctl");
    let settings = wallpaper.settings();
    command.args([
        "--user",
        "--timeout=5s",
        "call",
        "org.kde.plasmashell",
        "/PlasmaShell",
        "org.kde.PlasmaShell",
        "setWallpaper",
        "sa{sv}u",
        &wallpaper.plugin,
        &settings.len().to_string(),
    ]);
    for (name, value) in settings {
        command.args([name, if name == "FillMode" { "i" } else { "s" }, &value]);
    }
    command.arg(screen.to_string());
    let status = paths::status_bounded(command.stdout(std::process::Stdio::null()));
    ensure!(
        status.is_some_and(|status| status.success()),
        "Could not apply wallpaper on screen {screen}"
    );
    Ok(())
}
