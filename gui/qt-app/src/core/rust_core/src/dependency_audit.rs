//! Read-only check of dependency links and the artifacts used for installation.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::Value;

use crate::{dependency_registry as registry, deps, net, paths, stores, theme};

#[derive(Default)]
struct Options {
    theme: Option<String>,
    app: bool,
    themes_dir: Option<PathBuf>,
    json: bool,
    full: bool,
}

impl Options {
    fn parse(args: &[String]) -> Result<Self> {
        let mut options = Self::default();
        let mut args = args.iter().map(String::as_str);
        while let Some(arg) = args.next() {
            match arg {
                "--theme" => {
                    options.theme = Some(args.next().context("missing theme name")?.into())
                }
                "--themes-dir" => {
                    options.themes_dir =
                        Some(args.next().context("missing themes directory")?.into());
                }
                "--app" => options.app = true,
                "--json" => options.json = true,
                "--full" => options.full = true,
                arg if arg.starts_with("--theme=") => options.theme = Some(arg[8..].into()),
                arg if arg.starts_with("--themes-dir=") => {
                    options.themes_dir = Some(arg[13..].into())
                }
                _ => bail!("unknown dependencies audit option: {arg}"),
            }
        }
        anyhow::ensure!(
            !options.app || (options.theme.is_none() && options.themes_dir.is_none()),
            "--app cannot be combined with --theme or --themes-dir"
        );
        Ok(options)
    }
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Available,
    Missing,
    Unverified,
    Manual,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Missing => "missing",
            Self::Unverified => "unverified",
            Self::Manual => "manual",
        }
    }
}

#[derive(Serialize)]
struct Check {
    kind: &'static str,
    url: String,
    status: Status,
    detail: String,
}

impl Check {
    fn new(kind: &'static str, url: &str, status: Status, detail: impl Into<String>) -> Self {
        Self {
            kind,
            url: url.into(),
            status,
            detail: detail.into(),
        }
    }

    fn failed(kind: &'static str, url: &str, error: anyhow::Error) -> Self {
        let status = match error.downcast_ref::<ureq::Error>() {
            Some(ureq::Error::Status(404 | 410, _)) => Status::Missing,
            _ => Status::Unverified,
        };
        Self::new(kind, url, status, format!("{error:#}"))
    }
}

#[derive(Serialize)]
struct Item {
    dependency: deps::Dependency,
    themes: BTreeSet<String>,
    application: bool,
    installed: bool,
    checks: Vec<Check>,
}

fn collect(options: &Options) -> Result<Vec<Item>> {
    let mut items: Vec<Item> = Vec::new();
    let mut add = |name: Option<String>, dependency: deps::Dependency| {
        if let Some(item) = items.iter_mut().find(|item| item.dependency == dependency) {
            item.themes.extend(name);
        } else {
            items.push(Item {
                dependency,
                application: name.is_none(),
                themes: name.into_iter().collect(),
                installed: false,
                checks: Vec::new(),
            });
        }
    };
    if options.theme.is_none() {
        for dependency in registry::audit_app_requirements()? {
            add(None, dependency);
        }
    }
    if !options.app {
        let root = options
            .themes_dir
            .clone()
            .unwrap_or_else(paths::profiles_dir);
        if let Some(name) = &options.theme {
            paths::validate_profile_name(name)?;
            let dir = root.join(name);
            anyhow::ensure!(
                dir.join(theme::MANIFEST).is_file(),
                "no manifest for theme {name}"
            );
            for dependency in deps::registry_dependencies(&dir)? {
                add(Some(name.clone()), dependency);
            }
        } else {
            if options.themes_dir.is_some() {
                anyhow::ensure!(
                    root.is_dir(),
                    "themes directory does not exist: {}",
                    root.display()
                );
            }
            for (name, dependency) in registry::theme_requirements(&root)? {
                add(Some(name), dependency);
            }
        }
    }
    items.sort_by(|a, b| {
        (
            &a.dependency.source,
            &a.dependency.id,
            &a.dependency.name,
            &a.dependency.url,
        )
            .cmp(&(
                &b.dependency.source,
                &b.dependency.id,
                &b.dependency.name,
                &b.dependency.url,
            ))
    });
    Ok(items)
}

fn probe(kind: &'static str, url: &str, full: bool) -> Check {
    match net::probe(url, kind != "link", full) {
        Ok((code, size)) => Check::new(
            kind,
            url,
            Status::Available,
            format!("HTTP {code}, {size} bytes read"),
        ),
        Err(error) => Check::failed(kind, url, error),
    }
}

fn local_check(kind: &'static str, url: &str, present: bool, label: &str) -> Check {
    let status = if present {
        Status::Available
    } else {
        Status::Missing
    };
    Check::new(kind, url, status, label)
}

fn package_url(id: &str, cache: &Path) -> Result<String> {
    anyhow::ensure!(deps::safe_package(id), "invalid package name: {id}");
    let (status, stdout) = paths::output_bounded_for(
        Command::new("pacman")
            .args([
                "-Spdd",
                "--noconfirm",
                "--print-format",
                "%n %l",
                "--cachedir",
            ])
            .arg(cache)
            .args(["--", id])
            .stderr(Stdio::null()),
        Duration::from_secs(10),
    )
    .context("pacman unavailable or timed out")?;
    anyhow::ensure!(
        status.success(),
        "pacman could not resolve {id} in the configured sync databases"
    );
    let output = String::from_utf8(stdout)?;
    let url = output
        .lines()
        .filter_map(|line| line.split_once(' '))
        .find_map(|(name, url)| (name == id && !url.is_empty()).then_some(url))
        .with_context(|| format!("pacman returned no download location for {id}"))?;
    Ok(url.into())
}

fn aur_recipe(id: &str) -> Result<String> {
    anyhow::ensure!(deps::safe_package(id), "invalid AUR package name: {id}");
    // All allowed identifier bytes are literal in a query parameter except +.
    let id_query = id.replace('+', "%2B");
    let url = format!("https://aur.archlinux.org/rpc/v5/info?arg[]={id_query}");
    let metadata: Value = serde_json::from_str(&net::http_get(&url, 1 << 20)?)?;
    let entry = metadata["results"]
        .as_array()
        .context("invalid AUR RPC response")?
        .iter()
        .find(|entry| entry["Name"] == id)
        .with_context(|| format!("AUR has no package named {id}"))?;
    let path = entry["URLPath"]
        .as_str()
        .filter(|path| path.starts_with("/cgit/aur.git/snapshot/"))
        .context("AUR response has no recipe snapshot")?;
    Ok(format!("https://aur.archlinux.org{path}"))
}

fn app_package(d: &deps::Dependency) -> Option<&'static str> {
    Some(match d.name.as_str() {
        "Python" => "python",
        "PySide6" => "pyside6",
        "cargo" => "rust",
        "qdbus6" => "qt6-tools",
        "kreadconfig6" | "kwriteconfig6" => "kconfig",
        "plasma-apply-wallpaperimage" => "plasma-workspace",
        "kpackagetool6" => "kpackage",
        "magick" => "imagemagick",
        "wofi" => "wofi",
        "busctl" => "systemd",
        "org.kde.kirigami" => "kirigami",
        "org.kde.desktop" => "qqc2-desktop-style",
        "org.kde.layershell" => "layer-shell-qt",
        "org.kde.private.kquickcontrols" => "kdeclarative",
        _ => return None,
    })
}

fn artifact_urls(d: &deps::Dependency, cache: &Path) -> Result<Option<Vec<String>>> {
    let urls = match d.source.as_str() {
        "kde-store" => deps::store_files(&d.id)?
            .into_iter()
            .map(|(url, _)| url)
            .collect(),
        "package" => vec![package_url(&d.id, cache)?],
        "aur" => vec![aur_recipe(&d.id)?],
        "runtime" => match app_package(d) {
            Some(id) => vec![package_url(id, cache)?],
            None => return Ok(None),
        },
        "zed" => vec![stores::zed_download_url(&d.id)?],
        "vscode-marketplace" | "open-vsx" => {
            anyhow::ensure!(
                stores::valid_vsx_id(&d.id),
                "invalid editor extension id: {}",
                d.id
            );
            let url = if d.source == "vscode-marketplace" {
                stores::vscode_marketplace_download_url(&d.id)
            } else {
                stores::open_vsx_download_url(&d.id)
            };
            vec![stores::vsix_artifact_url(&url)?]
        }
        _ => return Ok(None),
    };
    Ok(Some(urls))
}

fn audit(item: &mut Item, cache: &Path, full: bool, online: bool) {
    let d = &item.dependency;
    item.installed = registry::is_installed(d);
    if item.application {
        item.checks
            .push(local_check("runtime", "", item.installed, &d.name));
    }
    if !d.url.is_empty() {
        let link = if Path::new(&d.url).is_absolute() {
            local_check("link", &d.url, Path::new(&d.url).exists(), "local path")
        } else if !online {
            Check::new("link", &d.url, Status::Unverified, "network disabled")
        } else {
            probe("link", &d.url, false)
        };
        item.checks.push(link);
    }
    let kind = if d.source == "aur" {
        "recipe"
    } else {
        "download"
    };
    if d.source == "aur" && ["yay", "paru"].iter().all(|bin| which::which(bin).is_err()) {
        item.checks.push(Check::new(
            "installer",
            "",
            Status::Unverified,
            "AUR helper not found (yay or paru)",
        ));
    }
    if !online
        && matches!(
            d.source.as_str(),
            "kde-store" | "aur" | "zed" | "open-vsx" | "vscode-marketplace" | "package" | "runtime"
        )
    {
        item.checks
            .push(Check::new(kind, "", Status::Unverified, "network disabled"));
        return;
    }
    match artifact_urls(d, cache) {
        Ok(Some(urls)) => {
            for url in urls.into_iter().collect::<BTreeSet<_>>() {
                let result = match url.strip_prefix("file://") {
                    Some(path) if matches!(d.source.as_str(), "package" | "runtime") => {
                        local_check(
                            kind,
                            &url,
                            Path::new(path).is_file(),
                            "local repository package",
                        )
                    }
                    _ => probe(kind, &url, full),
                };
                item.checks.push(result);
            }
        }
        Ok(None) => item.checks.push(Check::new(
            kind,
            "",
            Status::Manual,
            "no supported automatic download source",
        )),
        Err(error) => item.checks.push(Check::failed(kind, "", error)),
    }
}

pub(crate) fn cli(args: &[String]) -> Result<bool> {
    if matches!(args, [flag] if flag == "--help" || flag == "-h") {
        println!("Usage: kolira dependencies audit [--theme=NAME|--app] [--themes-dir=PATH] [--full] [--json]");
        return Ok(true);
    }
    let options = Options::parse(args)?;
    let mut items = collect(&options)?;
    let cache = tempfile::Builder::new()
        .prefix("kolira-dependency-audit-")
        .tempdir()?;
    let online = net::network_enabled();
    let chunk_size = items.len().div_ceil(6).max(1);
    std::thread::scope(|threads| {
        for chunk in items.chunks_mut(chunk_size) {
            let cache = cache.path();
            threads.spawn(move || {
                for item in chunk {
                    audit(item, cache, options.full, online);
                }
            });
        }
    });
    let available = items
        .iter()
        .filter(|item| {
            item.checks
                .iter()
                .all(|check| check.status == Status::Available)
        })
        .count();
    if options.json {
        println!(
            "{}",
            serde_json::json!({
                "ok": available == items.len(),
                "available": available,
                "total": items.len(),
                "full": options.full,
                "items": items
            })
        );
    } else {
        for item in &items {
            let d = &item.dependency;
            let scope = if item.application {
                "app".into()
            } else {
                item.themes.iter().cloned().collect::<Vec<_>>().join(", ")
            };
            let installed = if item.installed {
                "installed"
            } else {
                "not installed"
            };
            let confirmation = if d.exact {
                ""
            } else {
                "; source needs confirmation"
            };
            println!(
                "{} [{}: {}] ({scope}; {installed}{confirmation})",
                d.name, d.source, d.id
            );
            for check in &item.checks {
                let target = if check.url.is_empty() { "" } else { &check.url };
                println!(
                    "  {}: {} {} — {}",
                    check.kind,
                    check.status.label(),
                    target,
                    check.detail
                );
            }
        }
        println!("{available}/{} dependencies fully verified.", items.len());
    }
    Ok(available == items.len())
}
