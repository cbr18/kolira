//! Profile Core — native save/apply/diff/delete in Rust.
//!
//! 0.5.0 moved every mutation out of the bash script into this module. The
//! bash `kolira` no longer exists; the CLI (`src/bin/kolira`)
//! and the FFI library (`kolira_core.so`) both use these functions.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};

use crate::appearance;
use crate::config_parser::{ini_group_key, ini_group_lines};
use crate::paths::{
    active_file, backups_dir, config_home, live_path, profile_dir as safe_profile_dir,
    profiles_dir as kolira_profiles_dir, validate_profile_name,
};
use crate::tracked_apps::component_config_paths;
use crate::types::ProfileInfo;
use crate::wallpaper::{plasma_wallpaper_from, wallpaper_dir, APPLETSRC_REL};

/// Version of the `manifest.json` theme-file format written by this tool.
pub const MANIFEST_SCHEMA_VERSION: u32 = 1;

/// The formalised "theme text file" — a profile's metadata.
///
/// Written next to the legacy `manifest.txt` (kept for older tools). File
/// snapshots remain the source of truth; this JSON only describes them.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThemeManifest {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub tool_version: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub wallpaper: String,
    #[serde(default)]
    pub accent_from_wallpaper: bool,
    #[serde(default)]
    pub components: Vec<ManifestComponent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestComponent {
    pub id: String,
    #[serde(default)]
    pub paths: Vec<String>,
}

fn default_schema_version() -> u32 {
    MANIFEST_SCHEMA_VERSION
}

/// Build a `ThemeManifest` from the resolved tracked paths.
fn build_manifest(profile: &str, rel_paths: &[String]) -> ThemeManifest {
    let known = component_config_paths();
    let components: Vec<ManifestComponent> = known
        .into_iter()
        .filter_map(|(id, cpaths)| {
            let matched: Vec<String> = cpaths
                .iter()
                .filter(|p| rel_paths.contains(p))
                .cloned()
                .collect();
            if matched.is_empty() {
                None
            } else {
                Some(ManifestComponent { id, paths: matched })
            }
        })
        .collect();

    let accent_fw = ini_group_key(
        &config_home().join("kdeglobals"),
        "General",
        "accentColorFromWallpaper",
    )
    .as_deref()
        == Some("true");

    ThemeManifest {
        schema_version: MANIFEST_SCHEMA_VERSION,
        created_at: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        name: profile.to_string(),
        description: String::new(),
        wallpaper: String::new(),
        accent_from_wallpaper: accent_fw,
        components,
    }
}

/// Write `manifest.json` next to the profile snapshot.
fn write_json_manifest(target: &Path, manifest: &ThemeManifest) -> Result<()> {
    let json = serde_json::to_string_pretty(manifest)?;
    fs::write(target.join("manifest.json"), json + "\n")?;
    Ok(())
}

/// Read the `manifest.json` of a profile and return it (a fallback default when
/// the file is missing, so old profiles stay readable).
pub(crate) fn read_manifest(profile_dir: &Path) -> ThemeManifest {
    let path = profile_dir.join("manifest.json");
    fs::read_to_string(&path)
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or_else(|| ThemeManifest {
            name: profile_dir
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            ..Default::default()
        })
}

/// Read the description from the manifest json (empty string for old profiles).
pub fn get_profile_description(profile_name: &str) -> Result<String> {
    let dir = safe_profile_dir(profile_name)?;
    if crate::theme::is_package(&dir) {
        return Ok(crate::theme::load(&dir)?.description);
    }
    Ok(read_manifest(&dir).description)
}

/// Update a profile's description (rewrites `manifest.json` in place — no
/// other files in the snapshot are touched).
pub fn set_profile_description(profile_name: &str, description: &str) -> Result<()> {
    let dir = safe_profile_dir(profile_name)?;
    if !dir.is_dir() {
        return Err(anyhow!("Profile not found: {profile_name}"));
    }
    if crate::theme::is_package(&dir) {
        return crate::theme::set_description(profile_name, description);
    }
    let mut manifest = read_manifest(&dir);
    manifest.description = description.to_string();
    write_json_manifest(&dir, &manifest)
}

/// List all profiles
pub fn list_profiles() -> Result<Vec<ProfileInfo>> {
    let profiles_dir = kolira_profiles_dir();
    if !profiles_dir.exists() {
        return Ok(vec![]);
    }

    let mut profiles = Vec::new();

    for entry in fs::read_dir(&profiles_dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();

        if entry.file_type()?.is_dir() {
            if validate_profile_name(&name).is_err() {
                continue;
            }
            profiles.push(profile_info(&name)?);
        }
    }

    profiles.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(profiles)
}

/// Metadata for all clients; theme.json takes precedence over snapshot manifests.
pub fn profile_info(name: &str) -> Result<ProfileInfo> {
    let dir = safe_profile_dir(name)?;
    let manifest = read_manifest(&dir);
    let package = fs::read(dir.join("theme.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok());
    let created = package
        .as_ref()
        .and_then(|v| v["created"].as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| get_profile_created_at(&dir).unwrap_or_default());
    let description = package
        .as_ref()
        .and_then(|v| v["description"].as_str())
        .map(str::to_string)
        .unwrap_or(manifest.description);
    let wallpaper = package
        .as_ref()
        .and_then(|v| v["wallpaper"].as_str())
        .unwrap_or("")
        .to_string();
    Ok(ProfileInfo {
        name: name.into(),
        is_active: get_active_profile().unwrap_or_default() == name,
        components: get_profile_components(name)?,
        created_at: created,
        description,
        wallpaper_path: wallpaper,
    })
}

/// Get active profile name
pub fn get_active_profile() -> Result<String> {
    let active_file = active_file();
    if active_file.exists() {
        let content = fs::read_to_string(&active_file)?;
        let name = content.trim();
        if validate_profile_name(name).is_ok() {
            Ok(name.to_string())
        } else {
            Ok(String::new())
        }
    } else {
        Ok(String::new())
    }
}

/// Get components in a profile
///
/// A profile directory mirrors the real layout (`<profile>/.config/kwinrc`, …),
/// so components are detected through the same tracked-app registry the CLI
/// core uses — joining the bare component id to the profile root would look for
/// `<profile>/kwin` and find nothing.
pub fn get_profile_components(profile_name: &str) -> Result<Vec<String>> {
    let profile_dir = safe_profile_dir(profile_name)?;
    if !profile_dir.exists() {
        return Ok(vec![]);
    }

    let mut components = Vec::new();
    for (id, config_paths) in component_config_paths() {
        if config_paths
            .iter()
            .any(|rel_path| theme_file(&profile_dir, rel_path).exists())
        {
            components.push(id);
        }
    }
    Ok(components)
}

/// Get profile creation timestamp (manifest.json preferred, then manifest.txt)
fn get_profile_created_at(profile_path: &Path) -> Result<String> {
    let manifest = read_manifest(profile_path);
    if !manifest.created_at.is_empty() {
        return Ok(manifest.created_at);
    }
    let legacy = profile_path.join("manifest.txt");
    if legacy.exists() {
        let content = fs::read_to_string(&legacy)?;
        for line in content.lines() {
            if let Some(stamp) = line.strip_prefix("timestamp=") {
                return Ok(stamp.to_string());
            }
            if line.starts_with('[') {
                break;
            }
        }
    }
    Ok(String::new())
}

// ─────────────────────────────────────────────────────────────────────────────
// Shared helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Strict component selection for the FFI/GUI path (mirrors the CLI core):
/// `[]` means "nothing selected", never "all"; unknown ids are errors.
fn resolve_components(components: Option<Vec<String>>) -> Result<Vec<String>> {
    let known = component_config_paths();
    let ids: Vec<String> = match components {
        None => known.iter().map(|(id, _)| id.clone()).collect(),
        Some(list) => {
            if list.is_empty() {
                return Err(anyhow!("Select at least one component"));
            }
            let mut cleaned: Vec<String> = Vec::new();
            for component in list {
                if component.is_empty()
                    || component.contains(',')
                    || component.contains('=')
                    || component.contains('\n')
                {
                    return Err(anyhow!("Invalid component id: {component:?}"));
                }
                if !known.iter().any(|(id, _)| id == &component) {
                    return Err(anyhow!("Unknown component: {component}"));
                }
                if !cleaned.contains(&component) {
                    cleaned.push(component);
                }
            }
            if cleaned.is_empty() {
                return Err(anyhow!("Select at least one component"));
            }
            cleaned
        }
    };

    let mut paths: Vec<String> = Vec::new();
    for (id, config_paths) in &known {
        if ids.contains(id) {
            for rel in config_paths {
                if !paths.contains(rel) {
                    paths.push(rel.clone());
                }
            }
        }
    }
    Ok(paths)
}

fn no_apply() -> bool {
    std::env::var("KTM_THEME_NO_APPLY").as_deref() == Ok("1")
}

/// Run an external command ignoring the result (all hooks are best-effort).
fn run_external(cmd: &str, args: &[&str]) {
    if no_apply() {
        return;
    }
    crate::paths::log_step(&format!("run {cmd} {}", args.join(" ")));
    let status = crate::paths::status_bounded(
        Command::new(cmd)
            .args(args)
            .stderr(std::process::Stdio::null()),
    );
    if matches!(
        cmd,
        "plasma-apply-colorscheme"
            | "plasma-apply-lookandfeel"
            | "plasma-apply-desktoptheme"
            | "plasma-apply-cursortheme"
            | "kvantummanager"
            | "kwriteconfig6"
    ) && which::which(cmd).is_ok()
        && !status.is_some_and(|s| s.success())
    {
        crate::operation::note_hook_error(format!("{cmd} failed or timed out"));
    }
}

/// Run an external command and return its trimmed stdout (empty on failure).
fn run_external_capture(cmd: &str, args: &[&str]) -> String {
    if no_apply() {
        return String::new();
    }
    crate::paths::output_bounded(
        Command::new(cmd)
            .args(args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null()),
    )
    .map(|(_, out)| String::from_utf8_lossy(&out).trim().to_string())
    .unwrap_or_default()
}

pub(crate) fn unique_dir(root: &Path, prefix: &str) -> Result<PathBuf> {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    for attempt in 0..100 {
        let candidate = root.join(format!("{prefix}-{}-{nanos}-{attempt}", std::process::id()));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(anyhow!(
        "Could not create a unique directory under {}",
        root.display()
    ))
}

fn remove_path(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() || meta.is_file() {
        fs::remove_file(path)?;
    } else {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

/// `cp -a` semantics: symlinks stay symlinks, directories recurse, permissions
/// and modes are preserved.
pub(crate) fn copy_tree(src: &Path, dst: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(src)?;

    if meta.file_type().is_symlink() {
        let target = fs::read_link(src)?;
        std::os::unix::fs::symlink(target, dst)?;
        return Ok(());
    }

    if meta.is_dir() {
        fs::create_dir_all(dst)?;
        fs::set_permissions(dst, fs::Permissions::from_mode(meta.permissions().mode()))?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_tree(&entry.path(), &dst.join(entry.file_name()))?;
        }
        return Ok(());
    }

    if !meta.is_file() {
        return Err(anyhow!("Unsupported special file: {}", src.display()));
    }
    crate::gui_api::write_bytes(dst, &fs::read(src)?, Some(meta.permissions().mode()))?;
    Ok(())
}

/// Resolve a path that can be edited inside a private copy of a snapshot.
pub(crate) fn snapshot_relative<'a>(snapshot: &Path, path: &'a Path) -> Result<&'a str> {
    let relative = path
        .strip_prefix(snapshot)?
        .to_str()
        .context("Invalid snapshot path")?;
    for item in path.ancestors().take_while(|item| *item != snapshot) {
        anyhow::ensure!(!item.is_symlink(), "Symlink in snapshot path: {relative}");
    }
    Ok(relative)
}

pub(crate) fn snapshot_text(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(e.into()),
    }
}

/// Copy the tracked live files into a target directory.
/// `[ -e "$src" ] || continue` — broken symlinks and missing files are skipped.
fn copy_tracked_into(target: &Path, rel_paths: &[String]) -> Result<()> {
    fs::create_dir_all(target)?;
    for rel in rel_paths {
        if appearance::is_preserved(rel) {
            continue;
        }
        let src = live_path(rel);
        if !src.exists() {
            continue;
        }
        let dst = target.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        if fs::symlink_metadata(&dst).is_ok() {
            remove_path(&dst)?;
        }
        copy_tree(&src, &dst)
            .with_context(|| format!("Failed to copy {} -> {}", src.display(), dst.display()))?;
    }
    Ok(())
}

/// Save variant of [`copy_tracked_into`]: every file goes through
/// [`appearance::for_theme`] — only the look is stored (personal keys such as
/// screen scaling, key bindings or an SSH host never enter a theme).
fn copy_tracked_appearance(target: &Path, rel_paths: &[String]) -> Result<()> {
    fs::create_dir_all(target)?;
    for rel in rel_paths {
        if appearance::is_preserved(rel) {
            continue;
        }
        let src = live_path(rel);
        if !src.exists() {
            continue;
        }
        let dst = target.join(crate::obsidian::snapshot_rel(rel).unwrap_or_else(|| rel.clone()));
        if let Some(parent) = dst.parent() {
            for ancestor in parent.ancestors().take_while(|path| *path != target) {
                anyhow::ensure!(!ancestor.is_symlink(), "Symlink in snapshot path: {rel}");
            }
            fs::create_dir_all(parent)?;
        }
        if fs::symlink_metadata(&dst).is_ok() {
            remove_path(&dst)?;
        }
        let text = (src.is_file())
            .then(|| fs::read_to_string(&src).ok())
            .flatten();
        if rel == crate::extras::OMP_THEME {
            continue; // written below from the prompt the shell really uses
        }
        match text {
            Some(text) if !matches!(appearance::policy(rel), appearance::Policy::Whole) => {
                if let Some(look) = appearance::for_theme(rel, &text) {
                    fs::write(&dst, look)?;
                }
            }
            _ => copy_tree(&src, &dst).with_context(|| {
                format!("Failed to copy {} -> {}", src.display(), dst.display())
            })?,
        }
    }
    Ok(())
}

/// Theme files that come from elsewhere on save (no live change): the prompt
/// theme the shell's oh-my-posh line points to, and ghostty's look when the
/// user's config still holds it.
fn capture_derived(target: &Path, rel_paths: &[String]) -> Result<()> {
    if rel_paths.iter().any(|r| r == crate::extras::OMP_THEME) {
        let src =
            crate::extras::omp_current().unwrap_or_else(|| live_path(crate::extras::OMP_THEME));
        if src.is_file() {
            let dst = target.join(crate::extras::OMP_THEME);
            if let Some(p) = dst.parent() {
                fs::create_dir_all(p)?;
            }
            fs::copy(&src, &dst)?;
        }
    }
    if rel_paths.iter().any(|r| r == crate::extras::GHOSTTY_HOST)
        && !live_path(crate::extras::GHOSTTY_THEME).exists()
    {
        if let Ok(host) = fs::read_to_string(live_path(crate::extras::GHOSTTY_HOST)) {
            let (look, _) = crate::extras::ghostty_split(&host);
            if !look.trim().is_empty() {
                write_text(&target.join(crate::extras::GHOSTTY_THEME), &look)?;
            }
        }
    }
    Ok(())
}

/// One-time move of the look out of the user's kitty.conf / alacritty.toml
/// into the include files (the way ricers keep themes apart from config).
/// The host is backed up to `backups/pre-split-<app>-…` first.
pub(crate) fn split_live_hosts(rel_paths: &[String]) -> Result<()> {
    let mut splits = Vec::new();
    for (host, include) in [
        (appearance::KITTY_HOST, appearance::KITTY_THEME),
        (appearance::ALACRITTY_HOST, appearance::ALACRITTY_THEME),
    ] {
        if !rel_paths.iter().any(|r| r == host) {
            continue;
        }
        let host_path = live_path(host);
        let Some(text) = crate::paths::read_optional_text(&host_path)? else {
            continue;
        };
        let Some((_, look)) = appearance::include_from_host(host, &text)? else {
            continue;
        };
        let include_path = live_path(include);
        let existing = crate::paths::read_optional_text(&include_path)?.unwrap_or_default();
        // Lines from the host come last: they are what the user saw.
        let merged = merge_host_look(host, &existing, &look)
            .with_context(|| format!("Cannot merge {}", include_path.display()))?;
        let updated_host = if host == appearance::KITTY_HOST {
            appearance::kitty_host(&text)
        } else {
            appearance::alacritty_host(&text)?
        };
        splits.push((host, include, host_path, include_path, merged, updated_host));
    }
    for (host, include, host_path, include_path, merged, updated_host) in splits {
        let backups = backups_dir();
        fs::create_dir_all(&backups)?;
        let app = if host == appearance::KITTY_HOST {
            "kitty"
        } else {
            "alacritty"
        };
        let backup = unique_dir(&backups, &format!("pre-split-{app}"))?;
        copy_tracked_into(&backup, &[host.to_string(), include.to_string()])?;
        write_text(&include_path, &merged)?;
        write_text(&host_path, &updated_host)?;
    }
    Ok(())
}

fn merge_host_look(host: &str, existing: &str, look: &str) -> Result<String> {
    if host == appearance::KITTY_HOST {
        let separator = if existing.is_empty() || existing.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        return Ok(format!("{existing}{separator}{look}"));
    }
    merge_toml(existing, look)
}

fn capture_unsplit_terminal_look(target: &Path, rel_paths: &[String]) -> Result<()> {
    for (host, include) in [
        (appearance::KITTY_HOST, appearance::KITTY_THEME),
        (appearance::ALACRITTY_HOST, appearance::ALACRITTY_THEME),
    ] {
        if !rel_paths.iter().any(|rel| rel == host) {
            continue;
        }
        let Ok(text) = fs::read_to_string(live_path(host)) else {
            continue;
        };
        let Some((_, look)) = appearance::include_from_host(host, &text)? else {
            continue;
        };
        let file = target.join(include);
        let existing = fs::read_to_string(&file).unwrap_or_default();
        write_text(&file, &merge_host_look(host, &existing, &look)?)?;
    }
    Ok(())
}

/// `base` with every value of `over` set on top (tables merged key by key).
fn merge_toml(base: &str, over: &str) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = base.parse()?;
    let over: toml_edit::DocumentMut = over.parse()?;
    fn merge(into: &mut toml_edit::Table, from: &toml_edit::Table) {
        for (k, v) in from.iter() {
            match (
                into.get_mut(k).and_then(toml_edit::Item::as_table_mut),
                v.as_table(),
            ) {
                (Some(dst), Some(src)) => merge(dst, src),
                _ => {
                    into.insert(k, v.clone());
                }
            }
        }
    }
    merge(doc.as_table_mut(), over.as_table());
    Ok(doc.to_string())
}

fn write_text(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    crate::gui_api::write_bytes(path, text.as_bytes(), None)
        .with_context(|| format!("write {}", path.display()))
}

pub(crate) fn write_active(name: &str) -> Result<()> {
    validate_profile_name(name)?;
    let _lock = crate::gui_api::lock_file(&crate::paths::theme_root().join("active-marker.lock"))?;
    crate::gui_api::write_bytes(&active_file(), format!("{name}\n").as_bytes(), Some(0o600))
}

pub fn clear_stale_active(expected: &str) -> Result<bool> {
    let _lock = crate::operation::MutationGuard::acquire()?;
    validate_profile_name(expected)?;
    let _lock = crate::gui_api::lock_file(&crate::paths::theme_root().join("active-marker.lock"))?;
    if get_active_profile()? == expected && !safe_profile_dir(expected)?.is_dir() {
        if active_file().exists() {
            fs::remove_file(active_file())?;
        }
        return Ok(true);
    }
    Ok(false)
}

fn write_manifest(target: &Path, profile: &str, rel_paths: &[String]) -> Result<()> {
    // Legacy format: timestamp + tracked paths (kept for older tools that read
    // manifest.txt; the new format is manifest.json).
    let mut out = String::from("Generated by kolira\n");
    out.push_str(&format!(
        "timestamp={}\n",
        chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
    ));
    out.push_str(&format!(
        "user={}\n",
        std::env::var("USER").unwrap_or_default()
    ));
    out.push('\n');
    out.push_str("[tracked]\n");
    for rel in rel_paths {
        if appearance::is_preserved(rel) {
            continue;
        }
        out.push_str(rel);
        out.push('\n');
    }
    fs::write(target.join("manifest.txt"), out)?;

    // Formal "theme text file" (schema v1).
    write_json_manifest(target, &build_manifest(profile, rel_paths))
}

/// Best-effort KDE-effects snapshot (metadata only — never blocks a save/apply).
fn capture_kde_effects_state(target: &Path) -> Result<()> {
    let meta = target.join("metadata/kde");
    fs::create_dir_all(&meta)?;

    let mut notification = run_external_capture(
        "qdbus6",
        &[
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications.GetServerInformation",
        ],
    );
    if notification.is_empty() {
        notification = run_external_capture(
            "busctl",
            &[
                "--user",
                "call",
                "org.freedesktop.Notifications",
                "/org/freedesktop/Notifications",
                "org.freedesktop.Notifications",
                "GetServerInformation",
            ],
        );
    }

    let mut support =
        run_external_capture("qdbus6", &["org.kde.KWin", "/KWin", "supportInformation"]);
    if support.is_empty() {
        support = run_external_capture(
            "busctl",
            &[
                "--user",
                "call",
                "org.kde.KWin",
                "/KWin",
                "org.kde.KWin",
                "supportInformation",
            ],
        );
    }

    let mut active_effects =
        run_external_capture("qdbus6", &["org.kde.KWin", "/Effects", "activeEffects"]);
    if active_effects.is_empty() {
        active_effects = run_external_capture(
            "busctl",
            &[
                "--user",
                "call",
                "org.kde.KWin",
                "/Effects",
                "org.kde.kwin.Effects",
                "activeEffects",
            ],
        );
    }

    let mut loaded_effects =
        run_external_capture("qdbus6", &["org.kde.KWin", "/Effects", "loadedEffects"]);
    if loaded_effects.is_empty() {
        loaded_effects = run_external_capture(
            "busctl",
            &[
                "--user",
                "call",
                "org.kde.KWin",
                "/Effects",
                "org.kde.kwin.Effects",
                "loadedEffects",
            ],
        );
    }

    let kwinrc = config_home().join("kwinrc");
    let mut summary = String::from("Generated by kolira\n");
    summary.push_str(&format!(
        "timestamp={}\n",
        chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
    ));
    summary.push_str("\n[kwinrc: Plugins]\n");
    for key in [
        "glassEnabled",
        "blurEnabled",
        "better_blur_dxEnabled",
        "contrastEnabled",
        "translucencyEnabled",
    ] {
        summary.push_str(&format!(
            "{key}={}\n",
            ini_group_key(&kwinrc, "Plugins", key).unwrap_or_default()
        ));
    }
    summary.push_str("\n[notification-server]\n");
    summary.push_str(&notification);
    summary.push_str("\n\n[kwin-dbus-active-effects]\n");
    summary.push_str(&active_effects);
    summary.push_str("\n\n[kwin-dbus-loaded-effects]\n");
    summary.push_str(&loaded_effects);
    summary.push('\n');
    fs::write(meta.join("summary.txt"), summary)?;

    fs::write(meta.join("kwin-support-information.txt"), support)?;
    fs::write(
        meta.join("kwin-plugins.txt"),
        run_external_capture("kreadconfig6", &["--file", "kwinrc", "--group", "Plugins"]),
    )?;

    let mut glass = String::new();
    for group in [
        "Effect-blur",
        "Effect-blurplus",
        "Effect-better-blur-dx",
        "Effect-translucency",
    ] {
        glass.push_str(&format!("[{group}]\n"));
        for line in ini_group_lines(&kwinrc, group) {
            glass.push_str(&line);
            glass.push('\n');
        }
        glass.push('\n');
    }
    fs::write(meta.join("glass-and-blur-config.txt"), glass)?;
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Apply
// ─────────────────────────────────────────────────────────────────────────────

fn stop_plasma_shell_for_restore() {
    run_external(
        "systemctl",
        &["--user", "reset-failed", "plasma-plasmashell.service"],
    );
    run_external(
        "systemctl",
        &["--user", "stop", "plasma-plasmashell.service"],
    );
}

fn plasma_shell_active() -> bool {
    if no_apply() {
        return true;
    }
    if crate::paths::status_bounded(Command::new("systemctl").args([
        "--user",
        "is-active",
        "--quiet",
        "plasma-plasmashell.service",
    ]))
    .map(|s| s.success())
    .unwrap_or(true)
    {
        return true;
    }
    // Plasma can already be running outside the systemd unit (e.g. a manual
    // recovery launch). Check the actual session service before reporting a
    // failed restart and blocking all subsequent appearance mutations.
    crate::paths::status_bounded(Command::new("qdbus6").args([
        "org.kde.plasmashell",
        "/PlasmaShell",
        "org.freedesktop.DBus.Peer.Ping",
    ]))
    .is_some_and(|status| status.success())
}

fn start_plasma_shell() -> bool {
    if plasma_shell_active() {
        return true;
    }
    run_external(
        "systemctl",
        &["--user", "reset-failed", "plasma-plasmashell.service"],
    );
    run_external(
        "systemctl",
        &["--user", "start", "plasma-plasmashell.service"],
    );
    // The normal systemd job already waits for plasmashell's D-Bus name.
    if plasma_shell_active() {
        return true;
    }
    std::thread::sleep(std::time::Duration::from_secs(1));
    if plasma_shell_active() {
        return true;
    }
    run_external(
        "systemctl",
        &["--user", "reset-failed", "plasma-plasmashell.service"],
    );
    run_external(
        "systemctl",
        &["--user", "start", "plasma-plasmashell.service"],
    );
    plasma_shell_active()
}

/// Best-effort recovery when an adapter loses the applying CLI process.
pub fn recover_desktop_shell() {
    start_plasma_shell();
}

fn sync_kwin_effect(source: &Path, effect: &str) {
    let key = format!("{effect}Enabled");
    let enabled =
        ini_group_key(&source.join(".config/kwinrc"), "Plugins", &key).unwrap_or_default();
    match enabled.as_str() {
        "true" => run_external(
            "qdbus6",
            &["org.kde.KWin", "/Effects", "loadEffect", effect],
        ),
        "false" => run_external(
            "qdbus6",
            &["org.kde.KWin", "/Effects", "unloadEffect", effect],
        ),
        _ => {}
    }
}

fn apply_kitty_live(_source: &Path) {
    // Reload the receiver's merged config, including its generated theme file.
    let config = live_path(appearance::KITTY_HOST);
    if !config.is_file() || which::which("kitty").is_err() {
        return;
    }
    let config_str = config.to_string_lossy().to_string();
    // kitty appends `-<pid>` to the listen_on path: reload every instance.
    for socket in crate::palette::kitty_sockets() {
        reload_kitty(&socket, &config, &config_str);
    }
}

fn reload_kitty(socket: &str, config: &Path, config_str: &str) {
    run_external("kitty", &["@", "--to", socket, "load-config", config_str]);

    let config_text = std::fs::read_to_string(config).unwrap_or_default();
    let include_text = std::fs::read_to_string(
        config
            .parent()
            .unwrap_or(Path::new("."))
            .join("kolira.conf"),
    )
    .unwrap_or_default();
    let opacity = Some(format!("{config_text}\n{include_text}")).and_then(|content| {
        content.lines().find_map(|line| {
            let mut parts = line.split_whitespace();
            if parts.next() == Some("background_opacity") {
                parts.next().map(|v| v.to_string())
            } else {
                None
            }
        })
    });
    if let Some(opacity) = opacity {
        run_external(
            "kitty",
            &[
                "@",
                "--to",
                socket,
                "set-background-opacity",
                "--all",
                &opacity,
            ],
        );
    }

    run_external(
        "kitty",
        &[
            "@",
            "--to",
            socket,
            "set-colors",
            "--all",
            "--configured",
            config_str,
        ],
    );
}

/// Order of qdbus commands matches the historical bash script.
/// Characters that would make a reload command a shell-injection vector.
/// The command is never run through a shell; these are rejected up front so a
/// typo'd pipe or substitution fails loudly instead of half-running.
const RELOAD_COMMAND_FORBIDDEN: &[char] =
    &['|', '&', ';', '<', '>', '$', '`', '"', '\'', '\n', '\r'];

/// Validate a user-defined reload command: one binary resolvable via PATH plus
/// its arguments, no shell operators. Returns the argv for `Command`.
pub fn validate_reload_command(command: &str) -> Result<Vec<String>> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("Reload command is empty"));
    }
    if let Some(bad) = trimmed
        .chars()
        .find(|c| RELOAD_COMMAND_FORBIDDEN.contains(c))
    {
        return Err(anyhow!(
            "Reload command contains a forbidden shell character: {bad:?} \
             (commands run without a shell)"
        ));
    }
    let argv: Vec<String> = trimmed.split_whitespace().map(str::to_owned).collect();
    let binary = &argv[0];
    if which::which(binary).is_err() {
        return Err(anyhow!("Reload command binary not found in PATH: {binary}"));
    }
    Ok(argv)
}

/// Run the reload commands of the applied *custom* components (best-effort).
///
/// Fires after the files are copied and the built-in live hooks ran; an error
/// is a warning only — the apply itself has already succeeded. Skipped
/// entirely under `KTM_THEME_NO_APPLY=1`.
pub(crate) fn run_custom_reload_hooks(rel_paths: &[String]) {
    if no_apply() {
        return;
    }
    let Ok(custom) = crate::custom_components::load_custom_components() else {
        return;
    };
    for component in custom {
        let Some(command) = component.reload_command.as_deref() else {
            continue;
        };
        if command.trim().is_empty() {
            continue;
        }
        let applies = component.config_paths.iter().any(|p| rel_paths.contains(p));
        if !applies {
            continue;
        }
        match validate_reload_command(command) {
            Ok(argv) => {
                let mut iter = argv.into_iter();
                let binary = iter.next().unwrap_or_default();
                let status = crate::paths::status_bounded(
                    Command::new(&binary)
                        .args(iter.collect::<Vec<_>>())
                        .stderr(std::process::Stdio::null()),
                );
                match status {
                    Some(s) if s.success() => {}
                    Some(s) => {
                        eprintln!(
                            "Warning: reload command for '{}' exited with {s}",
                            component.id
                        )
                    }
                    None => eprintln!(
                        "Warning: could not run reload command for '{}'",
                        component.id
                    ),
                }
            }
            Err(e) => eprintln!(
                "Warning: invalid reload command for '{}': {e}",
                component.id
            ),
        }
    }
}

fn rgb_string_to_hex(value: &str) -> Option<String> {
    let parts: Vec<&str> = value.split(',').collect();
    if parts.len() != 3 {
        return None;
    }
    let rgb: Option<Vec<u8>> = parts
        .iter()
        .map(|part| part.trim().parse::<u8>().ok())
        .collect();
    let rgb = rgb?;
    Some(format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]))
}

/// Restoring kdeglobals is not enough: Qt/Plasma keeps the previous palette in
/// memory, so the scheme is re-applied explicitly.
///
/// Accent: an explicit `AccentColor` is passed along. When the profile takes
/// the accent from the wallpaper we do *not* compute it ourselves — Plasma
/// (plasmashell's accent service) reads `accentColorFromWallpaper` on start-up
/// and recomputes the accent from the restored wallpaper with its own
/// algorithm; `apply` restarts plasmashell right after these hooks. (Verified
/// 2026-11-04; this replaced an ImageMagick average-colour approximation.)
fn reapply_color_scheme(source: &Path) {
    let kdeglobals = source.join(".config/kdeglobals");
    let scheme = ini_group_key(&kdeglobals, "General", "ColorScheme").filter(|s| !s.is_empty());
    let wallpaper_flag = ini_group_key(&kdeglobals, "General", "accentColorFromWallpaper");
    let from_wallpaper = wallpaper_flag.as_deref() == Some("true");
    let explicit = ini_group_key(&kdeglobals, "General", "AccentColor")
        .and_then(|value| rgb_string_to_hex(&value));

    // The kded accent service (plasma_accentcolor_service) and plasmashell
    // learn about kdeglobals changes from KConfig D-Bus notifications, not from
    // the file restore_from_profile just copied — after paper → glass the
    // service still believed "accent from wallpaper = off" and dropped the
    // wallpaper accent. Re-write the flag with --notify; flip first, because
    // writing an unchanged value emits nothing.
    let (flag, flipped) = if from_wallpaper {
        ("true", "false")
    } else {
        ("false", "true")
    };
    if wallpaper_flag.is_some() {
        for value in [flipped, flag] {
            run_external(
                "kwriteconfig6",
                &[
                    "--notify",
                    "--file",
                    "kdeglobals",
                    "--group",
                    "General",
                    "--key",
                    "accentColorFromWallpaper",
                    value,
                ],
            );
        }
    }

    // Scheme first, accent in a separate call: given `--accent-color`,
    // plasma-apply-colorscheme sets only the accent and silently ignores the
    // scheme argument (verified 2026-11-04, Plasma 6).
    if let Some(scheme) = scheme {
        run_external("plasma-apply-colorscheme", &[&scheme]);
    }
    if let Some(accent) = explicit.filter(|_| !from_wallpaper) {
        run_external("plasma-apply-colorscheme", &["--accent-color", &accent]);
    }

    // The copied kdeglobals already names this scheme, so the call above is a
    // no-op ("already in use") and running apps keep the previous profile's
    // palette (paper's olive after switching to glass). Broadcast the palette
    // change ourselves — KGlobalSettings::PaletteChanged (0), the signal
    // plasma-apply-colorscheme emits when it does apply.
    notify_kglobal_settings(0); // PaletteChanged
}

fn notify_kglobal_settings(change: i32) {
    run_external(
        "dbus-send",
        &[
            "--session",
            "--type=signal",
            "/KGlobalSettings",
            "org.kde.KGlobalSettings.notifyChange",
            &format!("int32:{change}"),
            "int32:0",
        ],
    );
}

fn reapply_widget_style(source: &Path) {
    let kdeglobals = source.join(".config/kdeglobals");
    let Some(widget_style) = ini_group_key(&kdeglobals, "KDE", "widgetStyle") else {
        return;
    };
    if widget_style.is_empty() {
        return;
    }

    run_external(
        "kwriteconfig6",
        &[
            "--file",
            "kdeglobals",
            "--group",
            "KDE",
            "--key",
            "widgetStyle",
            &widget_style,
        ],
    );

    if widget_style == "kvantum" {
        reapply_kvantum_theme(source);
    }
    // Widgets in long-lived clients such as the KDE portal keep their style
    // after PaletteChanged. Ask Plasma integration to reload it after the
    // effective style and the Kvantum theme have both been set.
    notify_kglobal_settings(2); // StyleChanged
}

fn reapply_kvantum_theme(source: &Path) {
    let Some(theme) = ini_group_key(
        &source.join(".config/Kvantum/kvantum.kvconfig"),
        "General",
        "theme",
    ) else {
        return;
    };
    if theme.is_empty() {
        return;
    }
    // Without the theme the tool waits on a dialog; the report lists it as missing.
    if crate::deps::locate("kvantum", &theme).is_none() {
        eprintln!("Warning: Kvantum theme {theme} is not installed");
        return;
    }
    run_external("kvantummanager", &["--set", &theme]);
}

fn apply_live_hooks(source: &Path) -> bool {
    // Read the frozen effective config (snapshot plus restored baseline), never
    // via `kreadconfig6`: an older call passed the source as an extra argument, making
    // kreadconfig6 print --help into kdeglobals as the LookAndFeelPackage name.
    let look_and_feel = ini_group_key(
        &source.join(".config/kdeglobals"),
        "KDE",
        "LookAndFeelPackage",
    )
    .unwrap_or_default();
    if !look_and_feel.is_empty() {
        run_external(
            "kwriteconfig6",
            &[
                "--file",
                "kdeglobals",
                "--group",
                "KDE",
                "--key",
                "LookAndFeelPackage",
                &look_and_feel,
            ],
        );
    }

    reapply_color_scheme(source);
    reapply_widget_style(source);

    run_external("kbuildsycoca6", &[]);
    // Running apps reload icons only on KIconLoader's signal (what
    // plasma-changeicons emits); the copied kdeglobals alone changes nothing
    // until they restart.
    // One signal per icon group, as plasma-changeicons sends: a single one left
    // toolbars and panels of running apps with the old icons. The icon cache is
    // per theme name but can outlive a theme of the same name.
    if !no_apply() {
        let _ = fs::remove_file(crate::paths::cache_home().join("icon-cache.kcache"));
    }
    for group in 0..6 {
        run_external(
            "dbus-send",
            &[
                "--session",
                "--type=signal",
                "/KIconLoader",
                "org.kde.KIconLoader.iconChanged",
                &format!("int32:{group}"),
            ],
        );
    }
    run_external("systemctl", &["--user", "stop", "swaync.service"]);
    run_external("qdbus6", &["org.kde.KWin", "/KWin", "reconfigure"]);

    // Built into KWin: as the theme says (absent = KWin's default).
    for effect in ["blur", "contrast"] {
        sync_kwin_effect(source, effect);
        run_external(
            "qdbus6",
            &["org.kde.KWin", "/Effects", "reconfigureEffect", effect],
        );
    }
    // Reload the effective states restored/planned above, with native defaults.
    crate::kwin_effects::sync(&source.join(".config/kwinrc"));

    apply_kitty_live(source);
    start_plasma_shell()
}

/// Directories whose profile folder has a random per-install name.
const PROFILE_ROOTS: &[&str] = crate::browser_appearance::ROOTS;

/// The theme's copy of tracked file `rel` (a path on *this* machine). A
/// browser profile folder is named randomly per install (`gp0y8wrv.Default
/// (release)`), so a theme made elsewhere stores the same file under its
/// author's folder: fall back to the theme's profile folder holding it.
pub(crate) fn theme_file(theme: &Path, rel: &str) -> PathBuf {
    if let Some(slot) = crate::obsidian::snapshot_rel(rel) {
        let portable = theme.join(slot);
        if portable.exists() {
            return portable;
        }
    }
    let direct = theme.join(rel);
    if direct.exists() {
        return direct;
    }
    // Read earlier snapshots without renaming the user's stored theme files.
    let legacy = rel.replace("kolira", "theme-profile");
    if legacy != rel {
        let old = theme.join(&legacy);
        if old.exists() {
            return old;
        }
    }
    if let Some(name) = rel.strip_prefix(".config/kolira/") {
        for folder in ["kde-theme-profile", "theme-profile"] {
            let old = theme.join(".config").join(folder).join(name);
            if old.exists() {
                return old;
            }
        }
    }
    // Konsole: the receiver's default profile ← the theme's profile.
    if rel.starts_with(".local/share/konsole/") && rel.ends_with(".profile") {
        if let Ok(entries) = fs::read_dir(theme.join(".local/share/konsole")) {
            let mut profiles: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "profile"))
                .collect();
            profiles.sort();
            if let Some(p) = profiles.into_iter().next() {
                return p;
            }
        }
    }
    // Vencord and Vesktop share the themes/settings format.
    for (from, to) in [
        (".config/Vencord/", ".config/vesktop/"),
        (".config/vesktop/", ".config/Vencord/"),
    ] {
        if let Some(inner) = rel.strip_prefix(from) {
            let other = theme.join(to).join(inner);
            if other.exists() {
                return other;
            }
        }
    }
    for root in PROFILE_ROOTS {
        let Some(rest) = rel.strip_prefix(&format!("{root}/")) else {
            continue;
        };
        let Some((_, inner)) = rest.split_once('/') else {
            continue;
        };
        let zen = crate::browser_appearance::is_zen(rel);
        let family = if zen {
            &PROFILE_ROOTS[..3]
        } else {
            &PROFILE_ROOTS[3..]
        };
        for candidate in std::iter::once(root).chain(family.iter().filter(|r| *r != root)) {
            let Ok(entries) = fs::read_dir(theme.join(candidate)) else {
                continue;
            };
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.join(inner).exists())
                .collect();
            dirs.sort();
            if let Some(dir) = dirs.into_iter().next() {
                return dir.join(inner);
            }
        }
    }
    direct
}

/// Desktop-icon state in plasma appletsrc: icon positions per resolution and
/// which screen each desktop item sits on. Plasma rewrites these itself.
fn is_desktop_icon_key(group: &str, key: &str) -> bool {
    group == "[ScreenMapping]"
        || (group.ends_with("[General]")
            && matches!(key, "positions" | "changedPositions" | "lastResolution"))
}

/// `restored` (a theme's appletsrc) with every desktop-icon key taken from
/// `live` instead: switching themes must not move the user's desktop icons.
pub(crate) fn keep_desktop_icons(restored: &str, live: &str) -> String {
    let mut keep: Vec<(String, Vec<String>)> = Vec::new();
    let mut group = String::new();
    for line in live.lines() {
        if line.starts_with('[') {
            group = line.to_string();
            continue;
        }
        let Some((key, _)) = line.split_once('=') else {
            continue;
        };
        if is_desktop_icon_key(&group, key.trim()) {
            match keep.iter_mut().find(|(g, _)| *g == group) {
                Some((_, lines)) => lines.push(line.to_string()),
                None => keep.push((group.clone(), vec![line.to_string()])),
            }
        }
    }

    let mut out: Vec<String> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut group = String::new();
    let flush = |out: &mut Vec<String>, group: &str, seen: &mut Vec<String>| {
        if let Some((_, lines)) = keep.iter().find(|(g, _)| g == group) {
            // Before the blank separator line, if the group ends with one.
            let at = if out.last().is_some_and(|l| l.is_empty()) {
                out.len() - 1
            } else {
                out.len()
            };
            for (i, l) in lines.iter().enumerate() {
                out.insert(at + i, l.clone());
            }
            seen.push(group.to_string());
        }
    };
    for line in restored.lines() {
        if line.starts_with('[') {
            flush(&mut out, &group, &mut seen);
            group = line.to_string();
            out.push(line.to_string());
            continue;
        }
        if line
            .split_once('=')
            .is_some_and(|(k, _)| is_desktop_icon_key(&group, k.trim()))
        {
            continue;
        }
        out.push(line.to_string());
    }
    flush(&mut out, &group, &mut seen);
    for (g, lines) in &keep {
        if !seen.contains(g) {
            if out.last().is_some_and(|l| !l.is_empty()) {
                out.push(String::new());
            }
            out.push(g.clone());
            out.extend(lines.iter().cloned());
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
}

fn restore_from_profile(profile: &str, source: &Path, rel_paths: &[String]) -> Result<()> {
    let mut plan = crate::change_plan::Plan::default();
    plan_restore(profile, source, rel_paths, &mut plan)?;
    plan.commit()
}

fn merge_terminal_settings(include: &str, snapshot: &str, baseline: &str) -> Result<String> {
    use crate::field;
    let sparse = field::terminal_settings_only(include, snapshot)?;
    let mut text = if sparse { baseline } else { snapshot }.to_string();
    for id in field::terminal_fields(include) {
        let setting = field::field(id).context("Unknown terminal setting")?;
        let (from, current) = if sparse {
            (snapshot, baseline)
        } else {
            (baseline, snapshot)
        };
        if sparse || field::terminal_value(setting, current).is_none() {
            if let Some(value) = field::terminal_value(setting, from) {
                if field::terminal_value(setting, current).as_ref() != Some(&value) {
                    text = field::unset_terminal(setting, &text)?;
                    text = field::patched(setting, &text, &value)?;
                }
            }
        }
    }
    Ok(text)
}

fn terminal_baseline(host: &str, host_text: &str, include_text: &str) -> Result<String> {
    if host == appearance::KITTY_HOST {
        let mut offset = 0;
        let mut managed_include = None;
        for line in host_text.split_inclusive('\n') {
            let end = offset + line.len();
            if line.trim() == appearance::KITTY_INCLUDE {
                managed_include = Some((offset, end));
            }
            offset = end;
        }
        if let Some((start, end)) = managed_include {
            // Kitty reads the include in place and the last value wins.
            let before = appearance::kitty_split(&host_text[..start]).0;
            let after = appearance::kitty_split(&host_text[end..]).0;
            return merge_host_look(host, &merge_host_look(host, &before, include_text)?, &after);
        }
    }
    match appearance::include_from_host(host, host_text)? {
        Some((_, look)) => merge_host_look(host, include_text, &look),
        None => Ok(include_text.into()),
    }
}

pub(crate) fn alacritty_apply_warning(source: &Path, rels: &[String]) -> Option<String> {
    let host = appearance::ALACRITTY_HOST;
    let include = appearance::ALACRITTY_THEME;
    if !rels.iter().any(|rel| rel == host || rel == include)
        || !(theme_file(source, host).is_file() || theme_file(source, include).is_file())
    {
        return None;
    }
    let check = || -> Result<()> {
        if let Some(text) = crate::paths::read_optional_text(&live_path(host))? {
            appearance::alacritty_host(&appearance::repair_alacritty_import(&text)?)?;
        }
        if let Some(text) = crate::paths::read_optional_text(&live_path(include))? {
            text.parse::<toml_edit::DocumentMut>()
                .context("kolira.toml is not valid TOML")?;
        }
        Ok(())
    };
    check()
        .err()
        .map(|error| format!("Alacritty skipped: {error:#}"))
}

fn zen_stylesheet_paths<'a>(
    source: &'a Path,
    rels: &'a [String],
) -> impl Iterator<Item = (PathBuf, &'static str)> + 'a {
    let target = crate::theme::load(source).is_ok_and(|package| {
        package.zen_gradient.is_some()
            || (package.palette.is_some() && package.app_targets.iter().any(|app| app == "zen"))
    });
    rels.iter()
        .filter_map(move |rel| {
            (crate::browser_appearance::is_zen(rel)
                && (target || theme_file(source, rel).is_file()))
            .then(|| rel.strip_suffix("/user.js"))
            .flatten()
        })
        .flat_map(|profile| {
            [
                ("userChrome.css", "zen-userChrome.css"),
                ("userContent.css", "zen-userContent.css"),
            ]
            .into_iter()
            .map(move |(host, imported)| (live_path(profile).join("chrome").join(host), imported))
        })
}

pub(crate) fn plan_restore(
    profile: &str,
    source: &Path,
    rel_paths: &[String],
    plan: &mut crate::change_plan::Plan,
) -> Result<()> {
    if !source.is_dir() {
        return Err(anyhow!("Profile not found: {profile}"));
    }

    if rel_paths
        .iter()
        .any(|rel| std::path::Path::new(rel).starts_with(crate::spicetify::DIR))
    {
        crate::spicetify::preflight(source)?;
    }

    // The caller has already planned restoration of the prior theme here.
    // Read both files before splitting the host or replacing its include.
    let skip_alacritty = alacritty_apply_warning(source, rel_paths).is_some();
    let mut terminal_baselines = std::collections::BTreeMap::new();
    for (host, include) in appearance::TERMINAL_CONFIGS {
        if skip_alacritty && host == appearance::ALACRITTY_HOST {
            continue;
        }
        if rel_paths.iter().any(|rel| rel == host)
            && rel_paths.iter().any(|rel| rel == include)
            && (theme_file(source, include).is_file() || theme_file(source, host).is_file())
        {
            let mut baseline = plan.text(&live_path(include))?.unwrap_or_default();
            if let Some(host_text) = plan.text(&live_path(host))? {
                let host_text = if host == appearance::ALACRITTY_HOST {
                    appearance::repair_alacritty_import(&host_text)?
                } else {
                    host_text.into()
                };
                baseline = terminal_baseline(host, &host_text, &baseline)?;
            }
            terminal_baselines.insert(include, baseline);
        }
    }

    let obsidian = obsidian_overrides(source)?;
    for rel in rel_paths {
        if appearance::is_preserved(rel)
            || (skip_alacritty
                && matches!(
                    rel.as_str(),
                    appearance::ALACRITTY_HOST | appearance::ALACRITTY_THEME
                ))
        {
            continue;
        }
        if crate::obsidian::is_appearance(rel) && crate::obsidian::snapshot_rel(rel).is_some() {
            crate::obsidian::plan_saved(source, rel, &obsidian, plan)?;
            continue;
        }
        if crate::obsidian::is_theme_resource(rel) && crate::obsidian::snapshot_rel(rel).is_some() {
            continue;
        }
        let src = theme_file(source, rel);
        let dst = live_path(rel);
        if matches!(
            rel.as_str(),
            ".config/gtk-3.0/gtk.css" | crate::extras::GTK4_HOST
        ) {
            if let Some(live) = plan.text(&dst)? {
                let snapshot = plan.text(&src)?;
                if let Some(updated) =
                    appearance::gtk_without_noctalia(rel, &live, snapshot.as_deref())
                {
                    plan.write_text(&dst, updated, "noctalia_import")?;
                    continue;
                }
            }
        }
        match appearance::policy(rel) {
            appearance::Policy::BrowserHost => {}
            appearance::Policy::OmpHost => {
                // Only point existing oh-my-posh lines at the theme's prompt.
                if theme_file(source, crate::extras::OMP_THEME).is_file() && plan.is_file(&dst)? {
                    let live = plan.text(&dst)?.context("Config missing")?;
                    let updated = appearance::applied(rel, "", Some(&live))?;
                    if updated != live {
                        plan.write_text(&dst, updated, "apply")?;
                    }
                }
            }
            appearance::Policy::GhosttyHost => {
                if theme_file(source, crate::extras::GHOSTTY_THEME).is_file()
                    && (plan.is_file(&dst)? || which::which("ghostty").is_ok())
                {
                    let live = plan.text(&dst)?;
                    plan.write_text(
                        &dst,
                        appearance::applied(rel, "", live.as_deref())?,
                        "apply",
                    )?;
                }
            }
            appearance::Policy::KittyHost | appearance::Policy::AlacrittyHost => {
                let include = if rel == appearance::KITTY_HOST {
                    appearance::KITTY_THEME
                } else {
                    appearance::ALACRITTY_THEME
                };
                let has_include = theme_file(source, include).is_file();
                // Old themes keep the look inside the host config: derive the
                // include file from it (a new theme's include is restored as a
                // whole file by its own entry).
                if !has_include {
                    if let Some(theme_host) = plan.text(&src)? {
                        if let Some((inc, look)) = appearance::include_from_host(rel, &theme_host)?
                        {
                            let look = if let Some(baseline) = terminal_baselines.get(inc) {
                                merge_terminal_settings(inc, &look, baseline)?
                            } else {
                                look
                            };
                            plan.write_text(&live_path(inc), look, "apply")?;
                        }
                    }
                }
                let app = if rel == appearance::KITTY_HOST {
                    "kitty"
                } else {
                    "alacritty"
                };
                if (has_include || src.is_file())
                    && (plan.is_file(&dst)? || which::which(app).is_ok())
                {
                    let live = plan.text(&dst)?;
                    let live = if rel == appearance::ALACRITTY_HOST {
                        live.as_deref()
                            .map(appearance::repair_alacritty_import)
                            .transpose()?
                    } else {
                        live.as_deref().map(Into::into)
                    };
                    plan.write_text(
                        &dst,
                        appearance::applied(rel, "", live.as_deref())?,
                        "apply",
                    )?;
                }
            }
            policy => {
                if !src.exists() {
                    // The journal already reversed the previous theme. An
                    // omitted config must not erase the restored user baseline.
                    continue;
                }
                if crate::tracked_apps::app_absent_without_parent(
                    rel,
                    dst.parent()
                        .map(|p| plan.get(p))
                        .transpose()?
                        .is_some_and(|p| !matches!(p, crate::change_plan::Entry::Missing)),
                ) {
                    continue;
                }
                if let Some(baseline) = terminal_baselines.get(rel.as_str()) {
                    if let Some(snapshot) = plan.text(&src)? {
                        let merged = merge_terminal_settings(rel, &snapshot, baseline)?;
                        if merged != snapshot {
                            plan.write_text(&dst, merged, "apply")?;
                            continue;
                        }
                    }
                }
                let theme_text = ((!matches!(policy, appearance::Policy::Whole)
                    || crate::browser_appearance::is_colors(rel)
                    || crate::third_apps::is_asset(rel)
                    || rel == crate::terminal_apps::FZF_DATA
                    || rel == crate::terminal_apps::WOFI_COLORS)
                    && src.is_file())
                .then(|| plan.text(&src).ok().flatten())
                .flatten();
                let live_layout_file = matches!(
                    policy,
                    appearance::Policy::Appletsrc | appearance::Policy::PanelViews
                );
                if live_layout_file && !plan.is_file(&dst)? {
                    // No layout here yet: Plasma makes its default one; the
                    // theme never brings the author's layout.
                    continue;
                }
                match theme_text {
                    Some(theme_text) if matches!(policy, appearance::Policy::PanelViews) => {
                        let live = plan.text(&dst)?.unwrap_or_default();
                        let theme_layout = plan.text(&theme_file(source, APPLETSRC_REL))?;
                        let live_layout = plan.text(&live_path(APPLETSRC_REL))?;
                        let merged = crate::layout::panel_views_merge(
                            &theme_text,
                            &live,
                            theme_layout.as_deref(),
                            live_layout.as_deref(),
                        );
                        if merged != live {
                            plan.write_text(&dst, merged, "apply")?;
                        }
                    }
                    Some(theme_text) => {
                        let live = plan.text(&dst)?;
                        let merged = if crate::discord::is_settings(rel)
                            && crate::discord::selects_only_kolira(&theme_text)
                        {
                            let dir = dst
                                .parent()
                                .and_then(Path::parent)
                                .context("Discord directory")?;
                            let settings = appearance::jsonc_overlay(
                                &theme_text,
                                live.as_deref().unwrap_or_default(),
                                &["transparent"],
                            );
                            crate::discord::enable_after_noctalia(plan, dir, &settings)?
                        } else {
                            appearance::applied(rel, &theme_text, live.as_deref())?
                        };
                        if crate::browser_appearance::is_zen(rel)
                            && rel.ends_with("/user.js")
                            && merged == live.as_deref().unwrap_or_default()
                        {
                            continue;
                        }
                        plan.write_text(&dst, merged, "apply")?;
                        if rel.starts_with(".local/share/konsole/") && rel.ends_with(".profile") {
                            crate::konsole::plan_finish_profile(rel, plan)?;
                        }
                    }
                    None if Path::new(rel).starts_with(crate::spicetify::THEMES) => {
                        crate::spicetify::plan_theme_tree(plan, &src, &dst, rel)?;
                    }
                    None => plan.copy(&src, &dst, "apply").with_context(|| {
                        format!("Failed to restore {} -> {}", src.display(), dst.display())
                    })?,
                }
            }
        }
    }
    for (stylesheet, imported) in zen_stylesheet_paths(source, rel_paths) {
        if let crate::change_plan::Entry::File { bytes, .. } = plan.get(&stylesheet)? {
            let text = String::from_utf8(bytes)?;
            let path = crate::paths::cache_home()
                .join("noctalia/zen-browser")
                .join(imported);
            let updated = appearance::remove_css_imports(&text, |target| Path::new(target) == path);
            if updated != text {
                plan.write_text(&stylesheet, updated, "noctalia_import")?;
            }
        }
    }
    plan.put(
        &active_file(),
        crate::change_plan::Entry::File {
            bytes: format!("{profile}\n").into_bytes(),
            mode: 0o600,
        },
        "active_profile",
    )?;
    Ok(())
}

fn obsidian_overrides(source: &Path) -> Result<crate::obsidian::Overrides> {
    if crate::theme::is_package(source) {
        Ok(crate::theme::load(source)?.obsidian_overrides)
    } else {
        Ok(Default::default())
    }
}

pub(crate) fn missing_legacy_resources(source: &Path) -> Vec<crate::theme::Missing> {
    crate::field::capture(&crate::field::Base::Snapshot(source.to_path_buf()))
        .into_iter()
        .filter(|(id, value)| !crate::theme::available(id, value))
        .filter(|(id, value)| {
            !(id == "kvantum_theme"
                && source
                    .join(format!(
                        ".config/Kvantum/{}",
                        crate::field::value_str(value)
                    ))
                    .is_dir())
        })
        .map(|(id, value)| crate::theme::Missing {
            field: id,
            name: crate::field::value_str(&value),
            source: String::new(),
        })
        .collect()
}

/// Apply a profile natively. Returns the pre-apply backup directory.
///
/// Profile validation happens *before* Plasma is stopped — a missing profile
/// must not touch the running session.
pub fn apply_profile_impl(profile: &str, components: Option<Vec<String>>) -> Result<PathBuf> {
    validate_profile_name(profile)?;
    let rel_paths = resolve_components(components)?;
    if rel_paths.is_empty() {
        return Err(anyhow!("No valid components selected"));
    }
    apply_with_paths(profile, &rel_paths)
}

/// CLI variant: unknown components warn (like the historical bash script)
/// instead of failing; `--components=all` and a plain call select everything.
pub fn apply_profile_cli(profile: &str, components: Option<Vec<String>>) -> Result<PathBuf> {
    apply_profile_cli_keeping(profile, components, false)
}
pub fn apply_profile_cli_keeping(
    profile: &str,
    components: Option<Vec<String>>,
    keep_wallpaper: bool,
) -> Result<PathBuf> {
    validate_profile_name(profile)?;
    let rel_paths = resolve_cli_paths(components)?;
    if rel_paths.is_empty() {
        return Err(anyhow!("No valid components selected"));
    }
    apply_with_paths_keeping(profile, &rel_paths, keep_wallpaper, &[])
}

/// Apply every tracked file plus `extras` — the theme's own assets (its
/// colour scheme, Kvantum family, Look & Feel, …) whose paths the receiver's
/// live state does not name.
pub fn apply_profile_with(profile: &str, extras: &[String]) -> Result<PathBuf> {
    apply_profile_keeping(profile, extras, false, &[])
}

/// [`apply_profile_with`]; `keep_wallpaper`: the desktop keeps what it shows;
/// `keep_fields`: fields that keep their live value (what this machine lacks).
pub fn apply_profile_keeping(
    profile: &str,
    extras: &[String],
    keep_wallpaper: bool,
    keep_fields: &[String],
) -> Result<PathBuf> {
    apply_profile_staged(profile, extras, keep_wallpaper, keep_fields, None)
}

pub(crate) fn apply_profile_staged(
    profile: &str,
    extras: &[String],
    keep_wallpaper: bool,
    keep_fields: &[String],
    apps: Option<&crate::theme::Package>,
) -> Result<PathBuf> {
    validate_profile_name(profile)?;
    let dir = safe_profile_dir(profile)?;
    for relative in extras {
        crate::theme::validate_asset_restore(&dir, relative)?;
    }
    let mut rel_paths = resolve_cli_paths(None)?;
    for e in extras {
        if !appearance::is_preserved(e)
            && !e.contains("..")
            && !e.starts_with('/')
            && !rel_paths.contains(e)
        {
            rel_paths.push(e.clone());
        }
    }
    crate::operation::run(profile, || {
        apply_with_paths_keeping_inner(profile, &rel_paths, keep_wallpaper, keep_fields, apps)
    })
}

/// Warn about unknown components, keep the known ones (bash CLI behaviour).
pub fn resolve_cli_paths(components: Option<Vec<String>>) -> Result<Vec<String>> {
    let known = component_config_paths();
    let mut out: Vec<String> = Vec::new();
    match components {
        None => {
            for (_, paths) in &known {
                for p in paths {
                    if !out.contains(p) {
                        out.push(p.clone());
                    }
                }
            }
        }
        Some(list) => {
            for c in list {
                if let Some((_, paths)) = known.iter().find(|(id, _)| id == &c) {
                    for p in paths {
                        if !out.contains(p) {
                            out.push(p.clone());
                        }
                    }
                } else {
                    eprintln!("Warning: unknown component '{c}'");
                }
            }
        }
    }
    Ok(out)
}

const GTK3_SETTINGS: &str = ".config/gtk-3.0/settings.ini";

fn apply_with_paths(profile: &str, rel_paths: &[String]) -> Result<PathBuf> {
    apply_with_paths_keeping(profile, rel_paths, false, &[])
}

/// The live value of each field in `ids`, or KDE's default when it has none.
pub(crate) fn live_values(ids: &[String]) -> Vec<(String, serde_json::Value)> {
    let mut ids: Vec<String> = ids.to_vec();
    if ids
        .iter()
        .any(|id| matches!(id.as_str(), "decoration_theme" | "decoration_library"))
    {
        for field in [
            "decoration_library",
            "decoration_theme",
            "decoration_disabled",
        ] {
            if !ids.iter().any(|id| id == field) {
                ids.push(field.into());
            }
        }
    }
    ids.iter()
        .map(|id| {
            let live = crate::field::field(id)
                .and_then(|f| crate::field::read(f, &crate::field::Base::Live));
            if id == "decoration_disabled" {
                return (id.clone(), live.unwrap_or(serde_json::Value::Bool(false)));
            }
            let fallback = match id.as_str() {
                "icon_theme" => "breeze",
                "cursor_theme" => "breeze_cursors",
                "gtk_theme" => "Breeze",
                "plasma_theme" => "default",
                "decoration_theme" => "Breeze",
                "decoration_library" => "org.kde.breeze",
                _ => "Breeze",
            };
            (
                id.clone(),
                live.unwrap_or_else(|| serde_json::Value::from(fallback)),
            )
        })
        .collect()
}

fn apply_with_paths_keeping(
    profile: &str,
    rel_paths: &[String],
    keep_wallpaper: bool,
    keep_fields: &[String],
) -> Result<PathBuf> {
    crate::operation::run(profile, || {
        apply_with_paths_keeping_inner(profile, rel_paths, keep_wallpaper, keep_fields, None)
    })
}
fn apply_with_paths_keeping_inner(
    profile: &str,
    rel_paths: &[String],
    keep_wallpaper: bool,
    keep_fields: &[String],
    apps: Option<&crate::theme::Package>,
) -> Result<PathBuf> {
    crate::paths::log_step(&format!("apply {profile}: start"));
    let dir = safe_profile_dir(profile)?;
    if !dir.is_dir() {
        return Err(anyhow!("Profile not found: {profile}"));
    }
    let wallpaper_selection = if tracks_desktop_layout(rel_paths) {
        crate::wallpaper::manager::resolve_theme(profile, keep_wallpaper)?
    } else {
        Default::default()
    };
    let keep_wallpaper = keep_wallpaper || wallpaper_selection.keep_current;
    let skip_legacy_wallpaper = keep_wallpaper
        || wallpaper_selection.picked.is_some()
        || wallpaper_selection.suppress_legacy;

    let backups = backups_dir();
    fs::create_dir_all(&backups)?;
    // Reject a broad custom root before copying: its backup must never be
    // recursively included in itself (for example a component tracking .config).
    for relative in rel_paths {
        let path = live_path(relative);
        if backups.starts_with(&path)
            || crate::paths::theme_root()
                .join("operations")
                .starts_with(&path)
        {
            return Err(anyhow!("Apply footprint includes its own backup/state: {}; narrow the custom component paths",path.display()));
        }
    }
    let backup = unique_dir(&backups, &format!("pre-apply-{profile}"))?;
    fs::create_dir_all(&backup)?;
    fs::set_permissions(&backup, fs::Permissions::from_mode(0o700))?;
    if copy_tracked_into(&backup, rel_paths)
        .and(capture_kde_effects_state(&backup))
        .and(write_manifest(&backup, profile, rel_paths))
        .is_err()
    {
        let _ = fs::remove_dir_all(&backup);
        return Err(anyhow!("Failed to create pre-apply backup"));
    }

    // Freeze input and validate every config before stopping Plasma or undoing
    // the previous theme. The operation's recovery copy includes journal state.
    let prepared = backup.join("prepared-source");
    copy_tree(&dir, &prepared)?;
    validate_restore(&prepared, rel_paths)?;
    let mut footprint = resolve_cli_paths(None)?;
    footprint.extend_from_slice(rel_paths);
    footprint.extend(crate::undo::affected_paths());
    footprint.extend([
        ".config/konsolerc".into(),
        appearance::KITTY_THEME.into(),
        appearance::ALACRITTY_THEME.into(),
    ]);
    // bat derives a binary theme cache. Keep it in the same safety copy/journal
    // so a return restores even cached themes whose original source was removed.
    let bat_cache = crate::paths::cache_home().join("bat");
    let mut roots: Vec<PathBuf> = footprint
        .iter()
        .filter(|p| !appearance::is_preserved(p))
        .map(|p| live_path(p))
        .collect();
    roots.push(bat_cache.clone());
    if wallpaper_selection.picked.is_some() {
        roots.push(crate::wallpaper::manager::remembered_path(profile));
    }
    roots.extend([
        active_file(),
        crate::paths::theme_root().join("apply-journal"),
        wallpaper_dir(),
    ]);
    for f in crate::field::registry() {
        if let Some(path) = crate::field::file_for(f, &crate::field::Base::Live) {
            roots.push(path);
        }
    }
    // Wallpaper restore may use its original location outside the usual folder.
    if let Ok(original) = fs::read_to_string(prepared.join("wallpaper/source")) {
        if !original.trim().is_empty() {
            roots.push(PathBuf::from(original.trim()));
        }
    }
    let mut app_paths = Vec::new();
    let obsidian = obsidian_overrides(&prepared)?;
    let mut obsidian_plan = crate::change_plan::Plan::default();
    for rel in rel_paths.iter().filter(|rel| {
        crate::obsidian::is_appearance(rel) && crate::obsidian::snapshot_rel(rel).is_some()
    }) {
        crate::obsidian::plan_saved(&prepared, rel, &obsidian, &mut obsidian_plan)?;
    }
    app_paths.extend(obsidian_plan.after.keys().cloned());
    if !skip_legacy_wallpaper {
        let mut wallpaper_plan = crate::change_plan::Plan::default();
        plan_wallpaper(profile, &prepared, &mut wallpaper_plan)?;
        app_paths.extend(wallpaper_plan.after.keys().cloned());
    }
    if let Some(package) = apps {
        let mut plan = crate::change_plan::Plan::default();
        crate::app_sync::plan_apps(&prepared, package, &mut plan)?;
        app_paths.extend(plan.after.keys().cloned());
        // A restored konsolerc can select a different default profile.
        roots.push(crate::paths::data_home().join("konsole"));
    }
    roots.extend(app_paths.iter().cloned());
    roots.extend(zen_stylesheet_paths(&prepared, rel_paths).map(|(path, _)| path));
    crate::preview::verify_before_write(&prepared)?;
    crate::operation::prepare(&backup, roots)?;
    let dir = prepared;
    if !no_apply() {
        stop_plasma_shell_for_restore();
    }

    // Desktop icons are not part of the look: keep where they are now. Read
    // after plasmashell stopped — it writes its latest icon state on quit.
    let appletsrc = live_path(APPLETSRC_REL);
    let mut live_appletsrc = fs::read_to_string(&appletsrc).ok();
    // What the previous theme left goes first, so this theme starts from the
    // state before any theme (undo.rs). The journal covers the wallpaper folder
    // too: a wallpaper a theme restored there goes with the theme.
    let mut journal_rels: Vec<String> = rel_paths.to_vec();
    journal_rels.push(".cache/bat".into());
    journal_rels.push(".config/konsolerc".to_string()); // a theme may make its profile the default
    if let Ok(walls) = wallpaper_dir().strip_prefix(crate::paths::home_dir()) {
        journal_rels.push(walls.to_string_lossy().to_string());
    }
    if apps.is_some() {
        journal_rels.push(".local/share/konsole".into());
    }
    app_paths.extend(zen_stylesheet_paths(&dir, rel_paths).map(|(path, _)| path));
    journal_rels.extend(app_paths.iter().map(|path| {
        path.strip_prefix(crate::paths::config_home())
            .ok()
            .map(|p| format!(".config/{}", p.display()))
            .or_else(|| {
                path.strip_prefix(crate::paths::data_home())
                    .ok()
                    .map(|p| format!(".local/share/{}", p.display()))
            })
            .or_else(|| {
                path.strip_prefix(crate::paths::home_dir())
                    .ok()
                    .map(|p| p.to_string_lossy().to_string())
            })
            .unwrap_or_else(|| path.to_string_lossy().to_string())
    }));
    let kept = live_values(keep_fields);
    crate::paths::log_step("undoing the previous theme");
    let mut preserved_paths: Vec<PathBuf> = if keep_wallpaper {
        crate::wallpaper::manager::live_references()?
    } else {
        Vec::new()
    };
    let cava_before = fs::read(crate::paths::live_path(crate::extras::CAVA)).ok();
    let pywalfox_before = fs::read(crate::paths::cache_home().join("wal/colors.json")).ok();
    if let Some(warning) = alacritty_apply_warning(&dir, rel_paths) {
        eprintln!("{warning}");
        preserved_paths
            .extend([appearance::ALACRITTY_HOST, appearance::ALACRITTY_THEME].map(live_path));
    }
    let journal = crate::undo::revert_preserving(&preserved_paths)?;
    if !keep_wallpaper {
        live_appletsrc = fs::read_to_string(&appletsrc).ok();
    }
    let before = crate::undo::baseline(&journal_rels)?;
    crate::paths::log_step("restoring files");
    match restore_from_profile(profile, &dir, rel_paths) {
        Ok(()) => {
            if !kept.is_empty() {
                let only: Vec<&str> = kept.iter().map(|(id, _)| id.as_str()).collect();
                let report = crate::field::apply_with(&kept, &only);
                if !report.errors.is_empty() {
                    anyhow::bail!(
                        "Keeping installed fields failed: {}",
                        report.errors.join("; ")
                    );
                }
            }
            let mut post = crate::change_plan::Plan::default();
            let wallpaper = plan_post_restore(
                profile,
                &dir,
                rel_paths,
                skip_legacy_wallpaper,
                &kept,
                live_appletsrc.as_deref(),
                &mut post,
            )?;
            crate::extras::plan_libadwaita_palette(&mut post, &dir, rel_paths)?;
            post.commit()?;
            if theme_file(&dir, GTK3_SETTINGS).is_file() {
                // From the live file: it holds what was really applied, a theme
                // this machine lacks is not in it.
                let ini = live_path(GTK3_SETTINGS);
                let live_gtk = crate::theme::load(&dir)
                    .ok()
                    .and_then(|p| p.gsettings_gtk_theme)
                    .filter(|_| !keep_fields.iter().any(|f| f == "gtk_theme"));
                crate::field::sync_gtk_desktop_full(
                    live_gtk
                        .or_else(|| ini_group_key(&ini, "Settings", "gtk-theme-name"))
                        .as_deref(),
                    ini_group_key(&ini, "Settings", "gtk-application-prefer-dark-theme").as_deref(),
                    ini_group_key(&ini, "Settings", "gtk-icon-theme-name").as_deref(),
                    ini_group_key(&ini, "Settings", "gtk-cursor-theme-name").as_deref(),
                    ini_group_key(&ini, "Settings", "gtk-font-name").as_deref(),
                );
            }
            crate::paths::log_step("live hooks");
            let effective = backup.join("effective-hooks");
            for relative in [".config/kdeglobals", ".config/kwinrc", KVANTUM_CONFIG_REL] {
                let path = live_path(relative);
                if path.is_file() {
                    let target = effective.join(relative);
                    fs::create_dir_all(target.parent().context("hook config parent")?)?;
                    fs::copy(path, target)?;
                }
            }
            if !apply_live_hooks(&effective) {
                anyhow::bail!("plasmashell did not restart");
            }
            crate::paths::log_step("applying wallpaper after Plasma restart");
            if let Some(path) = wallpaper {
                let shown = plasma_wallpaper_from(&live_path(APPLETSRC_REL));
                if shown.as_deref() != Some(path.to_string_lossy().as_ref()) {
                    apply_wallpaper_live(&path);
                }
            }
            wallpaper_selection.apply(profile, &dir)?;
            crate::paths::log_step("syncing apps after wallpaper");
            run_custom_reload_hooks(rel_paths);
            if rel_paths
                .iter()
                .any(|path| crate::browser_appearance::is_zen(path))
            {
                let package = crate::theme::is_package(&dir)
                    .then(|| crate::theme::load(&dir))
                    .transpose()?;
                crate::zen::stage_gradient(&dir, package.as_ref());
            }
            if let Some(package) = apps {
                let mut plan = crate::change_plan::Plan::default();
                crate::app_sync::plan_apps(&dir, package, &mut plan)?;
                plan.commit()?;
                if plan
                    .after
                    .contains_key(&live_path(crate::appearance::KITTY_THEME))
                {
                    apply_kitty_live(&dir);
                }
            }
            let pywalfox_after = fs::read(crate::paths::cache_home().join("wal/colors.json")).ok();
            if pywalfox_after.is_some() && pywalfox_after != pywalfox_before {
                run_external("pywalfox", &["update"]);
            }
            let cava_after = fs::read(crate::paths::live_path(crate::extras::CAVA)).ok();
            if cava_after != cava_before {
                crate::extras::reload_cava();
            }
            let bat_source = dir.join(".config/bat/themes").is_dir();
            let bat_target = apps.is_some_and(|p| p.app_targets.iter().any(|t| t == "bat"));
            if (bat_source || bat_target) && !no_apply() && which::which("bat").is_ok() {
                let status = crate::paths::status_bounded(
                    std::process::Command::new("bat")
                        .args(["cache", "--build"])
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null()),
                );
                anyhow::ensure!(
                    status.is_some_and(|s| s.success()),
                    "bat cache --build failed or timed out"
                );
            }
            if !no_apply()
                && (dir.join(crate::four_apps::TMUX_DATA).is_file()
                    || apps.is_some_and(|p| p.app_targets.iter().any(|t| t == "tmux")))
                && live_path(crate::four_apps::TMUX_DATA).is_file()
            {
                crate::tmux_runtime::apply_live()?;
            }
            crate::undo::record(journal, &before).with_context(|| "apply journal")?;
            crate::paths::log_step(&format!("apply {profile}: done"));
            Ok(backup)
        }
        Err(e) => Err(e),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Wallpaper inside profiles
// ─────────────────────────────────────────────────────────────────────────────

/// `<profile>/wallpaper/` holds a copy of the desktop wallpaper plus `source`
/// (its original absolute path), so a profile survives a moved/deleted image.
const PROFILE_WALLPAPER_DIR: &str = "wallpaper";
const PROFILE_WALLPAPER_SOURCE: &str = "source";

/// Wallpaper belongs to the desktop layout component (plasma appletsrc).
pub(crate) fn tracks_desktop_layout(rel_paths: &[String]) -> bool {
    rel_paths.iter().any(|p| p == APPLETSRC_REL)
}

/// Copy the wallpaper Plasma shows into the snapshot being saved.
fn capture_wallpaper(target: &Path, rel_paths: &[String]) -> Result<()> {
    if !tracks_desktop_layout(rel_paths) {
        return Ok(());
    }
    let Some(current) = plasma_wallpaper_from(&live_path(APPLETSRC_REL)) else {
        return Ok(());
    };
    let source = PathBuf::from(&current);
    if !source.is_file() {
        return Ok(());
    }
    capture_wallpaper_file(target, &source)
}

pub(crate) fn capture_wallpaper_file(target: &Path, source: &Path) -> Result<()> {
    let name = source.file_name().context("Wallpaper file name")?;
    let dir = target.join(PROFILE_WALLPAPER_DIR);
    fs::create_dir_all(&dir)?;
    fs::copy(source, dir.join(name))
        .with_context(|| format!("Failed to copy wallpaper {}", source.display()))?;
    fs::write(
        dir.join(PROFILE_WALLPAPER_SOURCE),
        format!("{}\n", source.display()),
    )?;
    Ok(())
}

/// The wallpaper file a profile wants, restoring the saved copy when the
/// original is gone (back to its old path, else into [`wallpaper_dir`]; an
/// existing file is never overwritten). Falls back to `theme-bundle.json`'s
/// `wallpaper` path for profiles saved before copies existed.
pub fn profile_wallpaper(profile_dir: &Path) -> Option<PathBuf> {
    profile_wallpaper_in(profile_dir, &wallpaper_dir())
}

/// [`profile_wallpaper`] with an explicit wallpaper folder (tests).
fn profile_wallpaper_in(profile_dir: &Path, walls: &Path) -> Option<PathBuf> {
    let dir = profile_dir.join(PROFILE_WALLPAPER_DIR);
    let original = fs::read_to_string(dir.join(PROFILE_WALLPAPER_SOURCE))
        .ok()
        .map(|s| PathBuf::from(s.trim()))
        .filter(|p| !p.as_os_str().is_empty());
    let copy = fs::read_dir(&dir).ok().and_then(|entries| {
        entries
            .flatten()
            .map(|e| e.path())
            .find(|p| p.is_file() && p.file_name().is_some_and(|n| n != PROFILE_WALLPAPER_SOURCE))
    });

    if let Some(original) = original.as_ref().filter(|p| p.is_file()) {
        return Some(original.clone());
    }
    if let Some(copy) = copy {
        let name = copy.file_name()?.to_owned();
        // The original path only when its folder exists here: a theme from
        // another machine names e.g. ~/Изображения/Wallpaper — don't create
        // a localised folder, use this machine's wallpaper folder instead.
        let original = original.filter(|p| p.is_file() || p.parent().is_some_and(Path::is_dir));
        for target in [original, Some(walls.join(&name))].into_iter().flatten() {
            if target.is_file() {
                return Some(target);
            }
            let parent_ok = target
                .parent()
                .is_some_and(|p| fs::create_dir_all(p).is_ok());
            if parent_ok && fs::copy(&copy, &target).is_ok() {
                return Some(target);
            }
        }
        return Some(copy);
    }
    bundle_wallpaper(profile_dir)
}

fn bundle_wallpaper(profile_dir: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(profile_dir.join("theme-bundle.json")).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let path = PathBuf::from(json.get("wallpaper")?.as_str()?);
    path.is_file().then_some(path)
}

/// `plasma-apply-wallpaperimage` needs plasmashell's D-Bus API, which can lag
/// a moment behind a restart — retry briefly instead of failing silently.
pub(crate) fn apply_wallpaper_live(path: &Path) {
    if no_apply() {
        return;
    }
    // plasmashell may take a while to come back on a slow machine.
    for attempt in 0..20 {
        let applied = crate::paths::status_bounded(
            Command::new("plasma-apply-wallpaperimage")
                .arg(path)
                .stderr(std::process::Stdio::null()),
        )
        .map(|s| s.success())
        .unwrap_or(false);
        if applied {
            return;
        }
        if attempt < 19 {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
    eprintln!("Warning: could not apply wallpaper {}", path.display());
}

// ─────────────────────────────────────────────────────────────────────────────
// Active Kvantum theme inside profiles
// ─────────────────────────────────────────────────────────────────────────────

const KVANTUM_CONFIG_REL: &str = ".config/Kvantum/kvantum.kvconfig";

/// User Kvantum theme named by a `kvantum.kvconfig` (None for system themes,
/// which are not copied, and for unsafe names).
fn kvantum_theme_rel(kvantum_config: &Path) -> Option<String> {
    let theme = ini_group_key(kvantum_config, "General", "theme")?;
    let theme = theme.trim();
    if theme.is_empty() || theme.contains('/') || theme.starts_with('.') {
        return None;
    }
    Some(format!(".config/Kvantum/{theme}"))
}

/// Copy the *active* user Kvantum theme directory into the snapshot, so
/// profiles using a generated (`Kolira*`) or downloaded theme are
/// self-contained. Tied to the kvantum component.
fn capture_active_kvantum_theme(target: &Path, rel_paths: &[String]) -> Result<()> {
    if !rel_paths.iter().any(|p| p == KVANTUM_CONFIG_REL) {
        return Ok(());
    }
    capture_kvantum_from_config(target, &live_path(KVANTUM_CONFIG_REL))
}

pub(crate) fn capture_kvantum_from_config(target: &Path, config: &Path) -> Result<()> {
    let Some(rel) = kvantum_theme_rel(config) else {
        return Ok(());
    };
    let source = live_path(&rel);
    let dest = target.join(&rel);
    if !source.is_dir() || dest.exists() {
        return Ok(()); // system theme, or already tracked explicitly
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    copy_tree(&source, &dest)
        .with_context(|| format!("Failed to copy Kvantum theme {}", source.display()))
}

// ─────────────────────────────────────────────────────────────────────────────
// Save
// ─────────────────────────────────────────────────────────────────────────────

/// Save the current live state as a profile (atomic swap, pre-save backup).
pub fn save_profile_impl(profile: &str, components: Option<Vec<String>>) -> Result<()> {
    validate_profile_name(profile)?;
    reject_case_duplicate(profile)?;
    let rel_paths = resolve_components(components)?;
    if rel_paths.is_empty() {
        return Err(anyhow!("No valid components selected"));
    }
    save_with_paths(profile, &rel_paths)
}

/// CLI variant: bash-compatible component selection (warn + skip unknown).
pub fn save_profile_cli(profile: &str, components: Option<Vec<String>>) -> Result<()> {
    let _lock = crate::operation::MutationGuard::acquire()?;
    validate_profile_name(profile)?;
    reject_case_duplicate(profile)?;
    let rel_paths = resolve_cli_paths(components)?;
    if rel_paths.is_empty() {
        return Err(anyhow!("No valid components selected"));
    }
    save_with_paths(profile, &rel_paths)
}

fn save_with_paths(profile: &str, rel_paths: &[String]) -> Result<()> {
    let profiles = kolira_profiles_dir();
    fs::create_dir_all(&profiles)?;
    let tmp = unique_dir(&profiles, &format!(".save-{profile}"))?;
    let target = profiles.join(profile);
    let built = split_live_hosts(rel_paths)
        .and_then(|()| capture_snapshot(&tmp, profile, rel_paths, true, false))
        .and_then(|()| {
            if let Some(collection) = crate::theme::load(&target)
                .ok()
                .and_then(|package| package.wallpaper_collection)
            {
                for relative in collection.resources() {
                    let source = crate::wallpaper::catalog::bundled_file(&target, relative)?;
                    let destination = tmp.join(relative);
                    fs::create_dir_all(destination.parent().context("Wallpaper resource parent")?)?;
                    fs::copy(source, destination)?;
                }
            }
            Ok(())
        });

    if let Err(e) = built {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e.context(format!("Failed to save profile: {profile}")));
    }

    let backup: Option<PathBuf> = if fs::symlink_metadata(&target).is_ok() {
        let backups = backups_dir();
        fs::create_dir_all(&backups)?;
        let dir = unique_dir(&backups, &format!("pre-save-{profile}"))?;
        fs::rename(&target, &dir)?;
        Some(dir)
    } else {
        None
    };

    if let Err(e) = fs::rename(&tmp, &target) {
        let _ = fs::remove_dir_all(&tmp);
        if let Some(b) = backup {
            let _ = fs::rename(b, &target);
        }
        return Err(anyhow!(
            "Failed to activate the new profile snapshot: {profile}: {e}"
        ));
    }

    write_active(profile)?;
    Ok(())
}

pub(crate) fn capture_snapshot(
    target: &Path,
    profile: &str,
    rel_paths: &[String],
    include_wallpaper: bool,
    fold_terminal_hosts: bool,
) -> Result<()> {
    if fold_terminal_hosts {
        let staging = target.canonicalize()?;
        for rel in rel_paths {
            if let Ok(source) = live_path(rel).canonicalize() {
                anyhow::ensure!(
                    !staging.starts_with(source),
                    "A tracked path contains the theme directory: {rel}"
                );
            }
        }
    }
    copy_tracked_appearance(target, rel_paths)?;
    if fold_terminal_hosts {
        capture_unsplit_terminal_look(target, rel_paths)?;
    }
    crate::kwin_effects::pin_states(&target.join(".config/kwinrc"))?;
    capture_derived(target, rel_paths)?;
    if include_wallpaper {
        capture_wallpaper(target, rel_paths)?;
    }
    capture_active_kvantum_theme(target, rel_paths)?;
    let snapshot_paths: Vec<_> = rel_paths
        .iter()
        .map(|rel| crate::obsidian::snapshot_rel(rel).unwrap_or_else(|| rel.clone()))
        .collect();
    write_manifest(target, profile, &snapshot_paths)
}

/// Restore the appearance-only capture as a new Live baseline, with the same
/// preparation, native reload and recovery as a profile change.
pub(crate) fn restore_appearance_point(
    id: &str,
    source: &Path,
    gtk: &std::collections::BTreeMap<String, String>,
) -> Result<serde_json::Value> {
    let _lock = crate::operation::MutationGuard::acquire()?;
    let package = crate::theme::load(source)?;
    let mut rels = resolve_cli_paths(None)?;
    for asset in package
        .assets
        .iter()
        .filter(|asset| asset.kind != "wallpaper")
    {
        crate::theme::validate_asset_restore(source, &asset.path)?;
        if !rels.contains(&asset.path) {
            rels.push(asset.path.clone());
        }
    }
    validate_restore(source, &rels)?;
    let mut plan = crate::change_plan::Plan::default();
    let appletsrc = live_path(APPLETSRC_REL);
    let old_layout = plan.text(&appletsrc)?;
    plan_restore(id, source, &rels, &mut plan)?;
    // A manual point records the original GTK files and their absence.
    for rel in [crate::extras::GTK4_HOST, crate::extras::GTK4_CSS] {
        if !theme_file(source, rel).exists() {
            plan.remove(&live_path(rel), "restore_point")?;
        }
    }
    // Keep desktop icon positions and screen metadata when restoring appearance.
    if let (Some(live), Some(restored)) = (&old_layout, plan.text(&appletsrc)?) {
        plan.write_text(
            &appletsrc,
            keep_desktop_icons(&restored, live),
            "layout_preserved",
        )?;
    }
    let wallpaper = plan_post_restore(&package.name, source, &rels, false, &[], None, &mut plan)?;
    plan.remove(&active_file(), "new_baseline")?;
    let journal = crate::paths::theme_root().join("apply-journal");
    plan.remove(&journal.join("journal.json"), "new_baseline")?;
    let mut footprint: Vec<_> = plan.changed().map(|(path, _)| path.clone()).collect();
    footprint.extend([journal, live_path(".config/kdeglobals"), appletsrc]);
    crate::operation::run("", || {
        crate::operation::note_restored(id);
        let result = serde_json::json!({"kind":"restore","restored_operation":id,
            "operation_id":crate::operation::current_id()});
        crate::operation::note_report(result.clone())?;
        let safety = unique_dir(&backups_dir(), "pre-restore")?;
        crate::operation::prepare_live(&safety, footprint, gtk.keys().map(String::as_str))?;
        if !no_apply() {
            stop_plasma_shell_for_restore();
        }
        plan.commit()?;
        crate::operation::restore_gtk(gtk)?;
        recover_after_rollback()?;
        if let Some(path) = wallpaper {
            let displayed = plasma_wallpaper_from(&live_path(APPLETSRC_REL));
            if displayed.as_deref() != path.to_str() {
                apply_wallpaper_live(&path);
            }
        }
        Ok(result)
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// Delete / diff
// ─────────────────────────────────────────────────────────────────────────────

/// Delete a profile and clear the active marker when it pointed at it.
pub fn delete_profile(profile_name: &str) -> Result<()> {
    let _lock = crate::operation::MutationGuard::acquire()?;
    let profile_dir = safe_profile_dir(profile_name)?;
    if !profile_dir.exists() && !profile_dir.is_symlink() {
        return Err(anyhow!("Profile not found: {profile_name}"));
    }
    if profile_dir.is_symlink() || !profile_dir.is_dir() {
        fs::remove_file(&profile_dir)?;
    } else {
        fs::remove_dir_all(&profile_dir)?;
    }
    let _lock = crate::gui_api::lock_file(&crate::paths::theme_root().join("active-marker.lock"))?;
    let marker = active_file();
    if let Ok(active) = fs::read_to_string(&marker) {
        if active.trim() == profile_name {
            let _ = fs::remove_file(&marker);
        }
    }
    Ok(())
}

/// Clone a profile snapshot into a new profile (`kolira clone A B`).
///
/// Files are copied with `cp -a` semantics; `manifest.json` is rewritten with
/// the new name. The snapshot content, description and the original
/// `created_at` are kept — the clone IS the same theme.
/// Existing profile whose name equals `name` ignoring case but not exactly
/// (`paper` vs `Paper`): such pairs look identical in the UI and the app
/// theme follows names case-insensitively.
pub fn case_duplicate_of(name: &str) -> Option<String> {
    let entries = fs::read_dir(kolira_profiles_dir()).ok()?;
    entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .find(|existing| existing != name && existing.eq_ignore_ascii_case(name))
}

pub(crate) fn reject_case_duplicate(name: &str) -> Result<()> {
    match case_duplicate_of(name) {
        Some(existing) => Err(anyhow!(
            "Profile \"{existing}\" already exists — names may not differ only by case \
             (save as \"{existing}\" to overwrite it, or choose another name)"
        )),
        None => Ok(()),
    }
}

pub fn clone_profile(source: &str, target: &str) -> Result<()> {
    validate_profile_name(source)?;
    validate_profile_name(target)?;
    let src = safe_profile_dir(source)?;
    if !src.is_dir() {
        return Err(anyhow!("Profile not found: {source}"));
    }
    let dst = safe_profile_dir(target)?;
    if dst.symlink_metadata().is_ok() {
        return Err(anyhow!("Profile already exists: {target}"));
    }
    reject_case_duplicate(target)?;
    copy_tree(&src, &dst)?;
    if crate::theme::is_package(&dst) {
        crate::theme::rename_manifest(&dst, target)?;
        crate::wallpaper::library::sync_after_publish(target);
        return Ok(());
    }
    let mut manifest = read_manifest(&dst);
    manifest.name = target.to_string();
    write_json_manifest(&dst, &manifest)
}

/// Diff two profiles. Uses the system `diff` (coreutils) for a regular
/// recursive unified diff — the same output both cores already agree on.
/// Exit status 1 (differences found) is a normal result, not an error.
pub fn diff_profiles(profile_a: &str, profile_b: &str) -> Result<String> {
    validate_profile_name(profile_a)?;
    validate_profile_name(profile_b)?;
    let dir_a = safe_profile_dir(profile_a)?;
    let dir_b = safe_profile_dir(profile_b)?;
    if !dir_a.is_dir() {
        return Err(anyhow!("Profile not found: {profile_a}"));
    }
    if !dir_b.is_dir() {
        return Err(anyhow!("Profile not found: {profile_b}"));
    }

    let output = Command::new("diff")
        .args(["-ru", "--"])
        .arg(&dir_a)
        .arg(&dir_b)
        .output()
        .context("Failed to run diff")?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    match output.status.code() {
        Some(0) | Some(1) => Ok(stdout),
        _ => {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(anyhow!(if stderr.is_empty() { stdout } else { stderr }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{keep_desktop_icons, theme_file, validate_reload_command};

    #[test]
    fn legacy_generated_theme_files_remain_readable() {
        let t = tempfile::tempdir().unwrap();
        for rel in [
            ".config/kitty/kolira.conf",
            ".config/alacritty/kolira.toml",
            ".config/gtk-4.0/kolira.css",
            ".config/oh-my-posh/kolira.omp.json",
            ".config/ghostty/kolira",
            ".config/kolira/palette.json",
        ] {
            let old = t.path().join(rel.replace("kolira", "theme-profile"));
            std::fs::create_dir_all(old.parent().unwrap()).unwrap();
            std::fs::write(&old, "old").unwrap();
            assert_eq!(theme_file(t.path(), rel), old);
            let current = t.path().join(rel);
            std::fs::create_dir_all(current.parent().unwrap()).unwrap();
            std::fs::write(&current, "new").unwrap();
            assert_eq!(theme_file(t.path(), rel), current);
        }
    }

    #[test]
    fn browser_profiles_map_across_machines() {
        let t = tempfile::tempdir().unwrap();
        let theme = t.path();
        std::fs::create_dir_all(theme.join(".zen/abc.Default (release)/chrome")).unwrap();
        std::fs::write(theme.join(".zen/abc.Default (release)/user.js"), "x").unwrap();
        // The receiver's profile folder is named differently.
        assert_eq!(
            theme_file(theme, ".zen/xyz.Default (release)/user.js"),
            theme.join(".zen/abc.Default (release)/user.js")
        );
        assert_eq!(
            theme_file(theme, ".zen/xyz.Default (release)/chrome/none.css"),
            theme.join(".zen/xyz.Default (release)/chrome/none.css")
        );
        assert_eq!(
            theme_file(theme, ".config/kdeglobals"),
            theme.join(".config/kdeglobals")
        );
    }

    #[test]
    fn theme_apply_keeps_live_desktop_icons() {
        let theme = "[Containments][1][General]\npositions=OLD\nlastResolution=1x1\nsortMode=-1\n\n[Containments][2]\nplugin=org.kde.panel\nthickness=40\n\n[ScreenMapping]\nscreenMapping=OLD\n";
        let live = "[Containments][1][General]\npositions=NEW\nlastResolution=2x2\nsortMode=5\n\n[Containments][2]\nthickness=99\n\n[ScreenMapping]\nitemsOnDisabledScreens=NEW\nscreenMapping=NEW\n";
        let out = keep_desktop_icons(theme, live);
        // Icons from the live file …
        assert!(out.contains("positions=NEW") && out.contains("lastResolution=2x2"));
        assert!(out.contains("screenMapping=NEW") && out.contains("itemsOnDisabledScreens=NEW"));
        assert!(!out.contains("OLD"));
        // … everything else (panel, sorting) from the theme.
        assert!(out.contains("thickness=40") && out.contains("sortMode=-1"));
        assert!(!out.contains("thickness=99") && !out.contains("sortMode=5"));
        // A live icon group the theme lacks is added.
        let out = keep_desktop_icons("[Containments][2]\nthickness=40\n", live);
        assert!(out.contains("[Containments][1][General]\npositions=NEW"));
    }

    #[test]
    fn reload_command_accepts_binary_with_args() {
        // `sh` exists on any Unix CI image; validation never runs the command.
        let argv = validate_reload_command("sh -c echo").expect("sh must resolve via PATH");
        assert_eq!(argv, vec!["sh", "-c", "echo"]);
    }

    #[test]
    fn reload_command_rejects_shell_metacharacters() {
        for bad in [
            "echo a|b",
            "echo a&b",
            "echo a;b",
            "echo $(id)",
            "echo `id`",
            "echo \"x\"",
            "echo 'x'",
            "echo a>b",
            "echo a<b",
        ] {
            assert!(
                validate_reload_command(bad).is_err(),
                "{bad:?} must be rejected"
            );
        }
    }

    #[test]
    fn reload_command_rejects_empty_and_unknown_binary() {
        assert!(validate_reload_command("").is_err());
        assert!(validate_reload_command("   ").is_err());
        assert!(validate_reload_command("definitely-not-a-real-binary-ktm --x").is_err());
    }
}

#[cfg(test)]
mod wallpaper_tests {
    use super::*;

    #[test]
    fn profile_wallpaper_prefers_original_then_restores_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = tmp.path().join("profile");
        let saved = profile.join(PROFILE_WALLPAPER_DIR);
        fs::create_dir_all(&saved).unwrap();
        let original = tmp.path().join("walls/forest.jpg");
        fs::create_dir_all(original.parent().unwrap()).unwrap();
        fs::write(saved.join("forest.jpg"), b"jpeg-bytes").unwrap();
        fs::write(
            saved.join(PROFILE_WALLPAPER_SOURCE),
            format!("{}\n", original.display()),
        )
        .unwrap();

        // Original missing (its folder exists) → the copy is put back where it was.
        assert_eq!(profile_wallpaper(&profile), Some(original.clone()));
        assert_eq!(fs::read(&original).unwrap(), b"jpeg-bytes");

        // Original present (even if it changed) → used as is, never overwritten.
        fs::write(&original, b"edited").unwrap();
        assert_eq!(profile_wallpaper(&profile), Some(original.clone()));
        assert_eq!(fs::read(&original).unwrap(), b"edited");
    }

    #[test]
    fn profile_wallpaper_never_creates_a_foreign_folder() {
        // A theme from another machine names e.g. ~/Изображения/Wallpaper:
        // the copy goes to this machine's wallpaper folder instead.
        let tmp = tempfile::tempdir().unwrap();
        let profile = tmp.path().join("profile");
        let saved = profile.join(PROFILE_WALLPAPER_DIR);
        fs::create_dir_all(&saved).unwrap();
        let foreign = tmp.path().join("no-such-folder/Wallpaper/sea.jpg");
        fs::write(saved.join("sea.jpg"), b"jpeg").unwrap();
        fs::write(
            saved.join(PROFILE_WALLPAPER_SOURCE),
            format!("{}\n", foreign.display()),
        )
        .unwrap();
        let walls = tmp.path().join("my-walls");
        assert_eq!(
            profile_wallpaper_in(&profile, &walls),
            Some(walls.join("sea.jpg"))
        );
        assert!(!tmp.path().join("no-such-folder").exists());
    }

    #[test]
    fn profile_wallpaper_falls_back_to_bundle_path() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = tmp.path().join("old-profile");
        fs::create_dir_all(&profile).unwrap();
        let image = tmp.path().join("bundle.png");
        fs::write(&image, b"png").unwrap();
        fs::write(
            profile.join("theme-bundle.json"),
            format!("{{\"wallpaper\": \"{}\"}}", image.display()),
        )
        .unwrap();
        assert_eq!(profile_wallpaper(&profile), Some(image.clone()));
        fs::remove_file(&image).unwrap();
        assert_eq!(profile_wallpaper(&profile), None);
    }
}

/// Validate pure config merges without modifying the live machine.
fn validate_restore(source: &Path, rel_paths: &[String]) -> Result<()> {
    for rel in rel_paths {
        if appearance::is_preserved(rel) {
            continue;
        }
        let src = theme_file(source, rel);
        let policy = appearance::policy(rel);
        let dst = live_path(rel);
        let app_config = crate::browser_appearance::is_profile_file(rel)
            || rel.contains("/.obsidian/")
            || [
                ".config/Cursor/",
                ".config/zed/",
                ".config/nvim/",
                ".config/kitty/",
                ".config/fish/",
                ".config/fzf/",
                ".config/lazygit/",
                ".config/zellij/",
                ".config/opencode/",
                ".config/yazi/",
                ".config/bat/",
                ".config/btop/",
                ".config/cava/",
                ".config/micro/",
                ".config/lsd/",
                ".config/glow/",
                ".config/GIMP/",
                ".config/heroic/",
                ".local/share/PrismLauncher/",
                ".vim/",
                ".config/mpv/",
                ".config/cliamp/",
                ".config/VSCodium/",
                ".config/oh-my-posh/",
                ".config/wofi/",
                ".claude/",
                ".codex/",
            ]
            .iter()
            .any(|prefix| rel.starts_with(prefix))
            || crate::discord::is_settings(rel);
        if app_config && src.exists() {
            crate::app_sync::validate_live(&dst)?;
            for part in src.ancestors().take_while(|p| *p != source) {
                anyhow::ensure!(
                    !part.is_symlink(),
                    "Symlink in application snapshot: {}",
                    part.display()
                );
            }
        }
        if src.is_file() && dst.is_dir() {
            return Err(anyhow!("Config target is a directory: {}", dst.display()));
        }
        if (!matches!(policy, appearance::Policy::Whole)
            || crate::browser_appearance::is_colors(rel)
            || rel == crate::terminal_apps::FZF_DATA
            || rel == crate::terminal_apps::WOFI_COLORS)
            && src.exists()
        {
            if !src.is_file() {
                return Err(anyhow!("Expected config file: {}", src.display()));
            }
            let text = fs::read_to_string(&src)?;
            let live = fs::read_to_string(live_path(rel)).ok();
            appearance::applied(rel, &text, live.as_deref())?;
            if matches!(
                policy,
                appearance::Policy::KittyHost | appearance::Policy::AlacrittyHost
            ) {
                appearance::include_from_host(rel, &text)?;
            }
        }
    }
    Ok(())
}
/// Re-establish the desktop after restoring files. Optional hooks stay best effort.
pub(crate) fn recover_after_rollback() -> Result<()> {
    let source = tempfile::tempdir()?;
    for rel in [
        ".config/kdeglobals",
        ".config/kwinrc",
        ".config/kitty/kitty.conf",
    ] {
        let live = live_path(rel);
        if live.is_file() {
            let target = source.path().join(rel);
            fs::create_dir_all(target.parent().unwrap())?;
            fs::copy(live, target)?;
        }
    }
    reapply_color_scheme(source.path());
    reapply_widget_style(source.path());
    run_external("qdbus6", &["org.kde.KWin", "/KWin", "reconfigure"]);
    apply_kitty_live(source.path());
    if !start_plasma_shell() {
        return Err(anyhow!(
            "plasmashell did not restart; start plasma-plasmashell.service manually"
        ));
    }
    crate::operation::hook_checkpoint()
}

/// Refresh affected clients after restoring the narrower Inspector draft.
pub(crate) fn refresh_live_after_rollback(roots: &[PathBuf]) {
    let covers = |rel| {
        let path = live_path(rel);
        roots.iter().any(|root| path.starts_with(root))
    };
    if covers(".config/kdeglobals") {
        notify_kglobal_settings(0); // PaletteChanged
    }
    if covers(".config/kwinrc") || covers(".config/kcminputrc") {
        run_external("qdbus6", &["org.kde.KWin", "/KWin", "reconfigure"]);
    }
    if covers(".config/kitty/kitty.conf") {
        apply_kitty_live(&crate::paths::home_dir());
    }
}

/// Pure preflight used before dependency installers may run.
pub(crate) fn preflight(profile: &str, extras: &[String]) -> Result<()> {
    let source = safe_profile_dir(profile)?;
    if !source.is_dir() {
        return Err(anyhow!("Profile not found: {profile}"));
    }
    let mut paths = resolve_cli_paths(None)?;
    paths.extend_from_slice(extras);
    validate_restore(&source, &paths)
}

pub(crate) fn pause_for_recovery() {
    if !no_apply() {
        stop_plasma_shell_for_restore();
    }
}

/// File-only post-processing is shared verbatim with the read-only preview.
pub(crate) fn plan_post_restore(
    profile: &str,
    source: &Path,
    rels: &[String],
    keep_wallpaper: bool,
    kept: &[(String, serde_json::Value)],
    old_layout: Option<&str>,
    plan: &mut crate::change_plan::Plan,
) -> Result<Option<PathBuf>> {
    for (id, value) in kept {
        let Some(field) = crate::field::field(id) else {
            continue;
        };
        let Some(path) = crate::field::file_for(field, &crate::field::Base::Live) else {
            continue;
        };
        let text = plan.text(&path)?.unwrap_or_default();
        plan.write_text(
            &path,
            crate::field::set_ini_text(
                &text,
                &field.group,
                &field.key,
                &crate::field::value_str(value),
            ),
            "kept_missing",
        )?;
        for (key, gtk_key) in crate::field::GTK_MIRROR.iter().filter(|(key, _)| key == id) {
            let _ = key;
            for relative in [
                ".config/gtk-3.0/settings.ini",
                ".config/gtk-4.0/settings.ini",
            ] {
                let path = live_path(relative);
                let text = plan.text(&path)?.unwrap_or_default();
                plan.write_text(
                    &path,
                    crate::field::set_ini_text(
                        &text,
                        "Settings",
                        gtk_key,
                        &crate::field::value_str(value),
                    ),
                    "kept_missing",
                )?;
            }
        }
    }
    let appletsrc = live_path(APPLETSRC_REL);
    if let (Some(live), Some(restored)) = (old_layout, plan.text(&appletsrc)?) {
        let text = keep_desktop_icons(&restored, live);
        let text =
            if keep_wallpaper || crate::theme::load(source).is_ok_and(|p| p.wallpaper.is_none()) {
                crate::layout::keep_live_wallpaper(&text, live)
            } else {
                text
            };
        plan.write_text(&appletsrc, text, "layout_preserved")?;
    }
    let wallpaper = if tracks_desktop_layout(rels) && !keep_wallpaper {
        plan_wallpaper(profile, source, plan)?
    } else {
        None
    };
    if let (Some(path), Some(text)) = (&wallpaper, plan.text(&appletsrc)?) {
        let fixed =
            crate::layout::point_missing_wallpapers_with(&text, path, |file| plan.is_file(file))?;
        if fixed != text {
            plan.write_text(&appletsrc, fixed, "wallpaper")?;
        }
    }
    if rels.iter().any(|p| p == KVANTUM_CONFIG_REL) {
        if let Some(relative) = kvantum_theme_rel(&source.join(KVANTUM_CONFIG_REL)) {
            let saved = source.join(&relative);
            if saved.is_dir() && !rels.contains(&relative) {
                plan.copy(&saved, &live_path(&relative), "kvantum")?;
            }
        }
    }
    crate::kwin_effects::plan_sync(&source.join(".config/kwinrc"), plan)?;
    // The notification hook below always rewrites this flag, even when an
    // older snapshot omitted it. Include that persistent write in the plan.
    let globals = source.join(".config/kdeglobals");
    if !no_apply()
        && ini_group_key(&globals, "General", "ColorScheme").is_some_and(|v| !v.is_empty())
    {
        let flag = if ini_group_key(&globals, "General", "accentColorFromWallpaper").as_deref()
            == Some("true")
        {
            "true"
        } else {
            "false"
        };
        let path = live_path(".config/kdeglobals");
        let text = plan.text(&path)?.unwrap_or_default();
        plan.write_text(
            &path,
            crate::field::set_ini_text(&text, "General", "accentColorFromWallpaper", flag),
            "accent_notification",
        )?;
    }
    Ok(wallpaper)
}
fn plan_wallpaper(
    profile: &str,
    source: &Path,
    plan: &mut crate::change_plan::Plan,
) -> Result<Option<PathBuf>> {
    if let Ok(package) = crate::theme::load(source) {
        if let Some(relative) = &package.wallpaper {
            if let Ok(copy) = crate::wallpaper::catalog::bundled_file(source, relative) {
                let target = crate::wallpaper::library::default_target(profile, &copy)?;
                if !plan.is_file(&target)? {
                    plan.copy(&copy, &target, "wallpaper")?;
                }
                return Ok(Some(target));
            }
        } else if package.wallpaper_collection.is_some() {
            return Ok(None);
        }
    }
    let dir = source.join(PROFILE_WALLPAPER_DIR);
    let original = plan
        .text(&dir.join(PROFILE_WALLPAPER_SOURCE))?
        .map(|p| PathBuf::from(p.trim()))
        .filter(|p| !p.as_os_str().is_empty());
    if let Some(path) = &original {
        if plan.is_file(path)? {
            return Ok(Some(path.clone()));
        }
    }
    let copy = if dir.is_dir() {
        plan.children(&dir)?
            .into_iter()
            .find(|p| p.is_file() && p.file_name().is_some_and(|n| n != PROFILE_WALLPAPER_SOURCE))
    } else {
        None
    };
    if let Some(copy) = copy {
        let name = copy.file_name().context("Wallpaper name")?;
        let target = original
            .filter(|p| p.parent().is_some_and(Path::is_dir))
            .unwrap_or_else(|| wallpaper_dir().join(name));
        if !plan.is_file(&target)? {
            plan.copy(&copy, &target, "wallpaper")?;
        }
        return Ok(Some(target));
    }
    Ok(bundle_wallpaper(source))
}
