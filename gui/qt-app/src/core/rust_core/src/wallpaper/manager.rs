//! Resolves catalog selections and applies them under the appearance operation lock.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::catalog::{self, Card, Entry, Kind, Source};
use super::{provider, DesktopWallpapers, APPLETSRC_REL};
use crate::{dependency_registry, operation, paths, profile};

pub(crate) fn remembered_path(theme: &str) -> PathBuf {
    paths::theme_root()
        .join("wallpaper-selections")
        .join(format!("{theme}.json"))
}

fn remembered(theme: &str) -> Result<Value> {
    match fs::read(remembered_path(theme)) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(error) => Err(error.into()),
    }
}

#[derive(Default)]
pub(crate) struct ThemeSelection {
    pub(crate) keep_current: bool,
    pub(crate) suppress_legacy: bool,
    pub(crate) picked: Option<Card>,
    pub(crate) reason: Option<&'static str>,
    scaling: Option<String>,
    skipped_id: Option<String>,
}

impl ThemeSelection {
    pub(crate) fn report(&self) -> Value {
        let selected = self.picked.as_ref().map(|card| {
            let metadata = card.local_path.as_ref().and_then(|path| fs::metadata(path).ok());
            let size = metadata.as_ref().map(fs::Metadata::len);
            let modified = metadata.and_then(|meta| meta.modified().ok());
            json!({"id": card.entry.id, "title": card.entry.title, "type": card.entry.kind,
                "path": card.local_path, "scaling": self.scaling, "size": size, "modified": modified})
        });
        json!({"selected": selected, "keep_current": self.keep_current, "suppress_legacy": self.suppress_legacy,
            "reason": self.reason, "skipped_id": self.skipped_id})
    }

    pub(crate) fn apply(&self, theme: &str, prepared: &Path) -> Result<()> {
        if let Some(card) = &self.picked {
            let path = apply_to_desktops(
                card,
                self.scaling.as_deref(),
                &observations()?,
                Some(prepared),
            )?;
            record_selection(theme, &card.entry, self.scaling.as_deref(), &path, false)?;
        }
        Ok(())
    }
}

fn record_selection(
    theme: &str,
    entry: &Entry,
    scaling: Option<&str>,
    path: &Path,
    explicit: bool,
) -> Result<()> {
    let mut state = remembered(theme)?;
    state["displayed"] = json!({"id": entry.id, "path": path});
    if explicit {
        state["id"] = json!(entry.id);
        state["identity"] = json!(selection_identity(entry)?);
        state["scaling"] = json!(scaling);
    }
    dependency_registry::atomic_json(&remembered_path(theme), &state)
}

fn selection_identity(entry: &Entry) -> Result<String> {
    Ok(crate::share::sha256_hex(&serde_json::to_vec(&(
        entry.kind,
        &entry.source,
    ))?))
}

fn theme_names() -> Result<Vec<String>> {
    Ok(profile::list_profiles()?
        .into_iter()
        .map(|profile| profile.name)
        .collect())
}

pub fn model(name: Option<&str>, all: bool) -> Result<Value> {
    let active = profile::get_active_profile().unwrap_or_default();
    let names = theme_names()?;
    let name = name
        .or((!active.is_empty()).then_some(&active))
        .or_else(|| names.first().map(String::as_str));
    let providers = provider::list();
    let library = catalog::library_dir();
    if name.is_none() && !all {
        return Ok(
            json!({"themes": names, "active_theme": active, "providers": providers, "library": library, "items": []}),
        );
    }
    let (entries, default, mut errors) = if all {
        (super::library::cards(&names)?, None, Vec::new())
    } else {
        let catalog = catalog::list(name)?;
        (catalog.items, catalog.default_id, catalog.errors)
    };
    let actual = if all || name == Some(active.as_str()) {
        observations()
            .ok()
            .map(|screens| {
                screens
                    .values()
                    .map(provider::displayed_path)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let state = if all {
        Value::Null
    } else {
        remembered(name.context("Missing theme")?)?
    };
    let legacy_path = name
        .and_then(|name| paths::profile_dir(name).ok())
        .and_then(|dir| fs::read_to_string(dir.join("wallpaper/source")).ok());
    let mut items = Vec::with_capacity(entries.len());
    let mut posters = Vec::new();
    for mut card in entries {
        if card.local_path.is_none() {
            let (problem, retry) = match &card.entry.source {
                Source::Remote { .. } => {
                    (card.download.as_ref().and_then(|job| job.problem()), true)
                }
                _ => (Some("Wallpaper file is missing"), false),
            };
            if let Some(reason) = problem {
                if !card.hidden {
                    errors.push(catalog::issue(
                        &serde_json::to_value(&card.entry)?,
                        reason,
                        retry,
                    ));
                }
                continue;
            }
        }
        if !card.hidden && card.entry.kind == Kind::Video && card.poster_path.is_none() {
            card.poster_path = card.local_path.as_deref().and_then(super::poster::cached);
            if card.poster_path.is_none() {
                posters.extend(card.local_path.iter().cloned());
            }
        }
        let mut value = serde_json::to_value(&card)?;
        let path = card.local_path.as_ref().and_then(|path| path.to_str());
        let displayed = &state["displayed"];
        let installed = providers.iter().any(|info| info.supports(card.entry.kind));
        value["provider_available"] = json!(installed);
        value["active"] = json!(
            !actual.is_empty()
                && actual
                    .iter()
                    .all(|current| current.as_deref().is_some_and(|current| {
                        Some(current) == path
                            || (all
                                && path.is_some_and(|candidate| {
                                    super::library::same_bytes(
                                        Path::new(current),
                                        Path::new(candidate),
                                    )
                                }))
                            || (displayed["id"] == card.entry.id && displayed["path"] == current)
                            || (card.entry.id == catalog::LEGACY_ID
                                && legacy_path.as_deref().map(str::trim) == Some(current))
                    }))
        );
        items.push(value);
    }
    let posters_pending = super::poster::schedule(&posters);
    Ok(
        json!({"themes": names, "active_theme": active, "theme": name, "providers": providers,
        "library": library, "default_id": default, "items": items, "errors": errors, "posters_pending": posters_pending}),
    )
}

pub(crate) fn resolve_theme(theme: &str, keep: bool) -> Result<ThemeSelection> {
    if keep {
        return Ok(ThemeSelection {
            keep_current: true,
            ..ThemeSelection::default()
        });
    }
    let catalog = catalog::list(Some(theme))?;
    let remembered = remembered(theme)?;
    let last = remembered["id"].as_str();
    let picked = last
        .and_then(|id| {
            catalog
                .items
                .iter()
                .position(|card| card.entry.id == id && !card.hidden)
        })
        .or_else(|| {
            catalog.default_id.as_ref().and_then(|id| {
                catalog
                    .items
                    .iter()
                    .position(|card| card.entry.id == *id && !card.hidden)
            })
        });
    let Some(picked) = picked else {
        return Ok(ThemeSelection {
            suppress_legacy: catalog
                .items
                .iter()
                .any(|card| card.entry.id == catalog::LEGACY_ID && card.hidden),
            ..ThemeSelection::default()
        });
    };
    let mut items = catalog.items;
    let card = items.remove(picked);
    if card.entry.id == catalog::LEGACY_ID && last != Some(catalog::LEGACY_ID) {
        return Ok(ThemeSelection::default());
    }
    let explicit = last == Some(card.entry.id.as_str())
        && remembered["identity"] == selection_identity(&card.entry)?;
    let reason = if card.entry.kind == Kind::Video && !explicit {
        Some("video_requires_confirmation")
    } else if card.local_path.is_none() {
        Some("media_unavailable")
    } else if provider::for_kind(card.entry.kind).is_err() {
        Some("provider_unavailable")
    } else {
        None
    };
    if let Some(reason) = reason {
        let fallback = items.iter().any(|other| {
            other.entry.id == catalog::LEGACY_ID && !other.hidden && other.local_path.is_some()
        });
        return Ok(ThemeSelection {
            keep_current: !fallback,
            reason: Some(reason),
            skipped_id: Some(card.entry.id),
            ..ThemeSelection::default()
        });
    }
    let scaling = explicit
        .then(|| remembered["scaling"].as_str())
        .flatten()
        .map(str::to_owned);
    Ok(ThemeSelection {
        picked: Some(card),
        scaling,
        ..ThemeSelection::default()
    })
}

pub(crate) fn live_references() -> Result<Vec<PathBuf>> {
    let layout = paths::live_path(APPLETSRC_REL);
    let walls = match fs::read_to_string(layout) {
        Ok(content) => crate::layout::desktop_wallpapers(&content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    Ok(walls
        .values()
        .flat_map(provider::referenced_paths)
        .map(PathBuf::from)
        .collect())
}

pub(crate) fn live_contains(cache_id: &str) -> Result<bool> {
    let layout = paths::live_path(APPLETSRC_REL);
    match fs::read_to_string(layout) {
        Ok(text) if text.contains(cache_id) => return Ok(true),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    if !crate::field::no_apply() && std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() {
        return Ok(super::observe_draft()?.values().any(|wallpaper| {
            wallpaper
                .settings()
                .iter()
                .any(|(_, value)| value.contains(cache_id))
        }));
    }
    Ok(false)
}

fn observations() -> Result<DesktopWallpapers> {
    let mut actual = super::observe_draft()?;
    actual.retain(|_, screen| screen.screen.is_some());
    ensure!(
        !actual.is_empty(),
        "Plasma has no connected desktop available for wallpaper"
    );
    Ok(actual)
}

/// Start background downloads for visible remote images of a theme so the photos
/// become ready without an explicit Download. Videos are never prefetched (too
/// heavy and they require explicit consent). Errors (offline, network disabled)
/// are swallowed: prefetch is best-effort and must never break the catalogue.
pub fn prefetch(theme: Option<&str>) -> Result<Value> {
    let name = match theme {
        Some(name) => name.to_owned(),
        None => profile::get_active_profile()?,
    };
    let catalog = catalog::list(Some(&name))?;
    let mut started = Vec::new();
    let mut running = Vec::new();
    for card in &catalog.items {
        if card.hidden
            || card.entry.kind != Kind::Image
            || !matches!(card.entry.source, Source::Remote { .. })
        {
            continue;
        }
        if card.local_path.is_some()
            || card
                .download
                .as_ref()
                .is_some_and(|job| job.problem().is_some())
        {
            continue;
        }
        if super::download::is_running(&name, &card.entry) {
            running.push(card.entry.id.clone());
            continue;
        }
        if super::download::start(Some(&name), &card.entry.id).is_ok() {
            started.push(card.entry.id.clone());
        }
    }
    Ok(json!({"theme": name, "started": started, "running": running}))
}

pub fn current() -> Result<Value> {
    let screens = observations()?;
    let current: Vec<_> = screens
        .iter()
        .map(|(id, screen)| {
            json!({
                "containment": id, "screen": screen.screen, "plugin": screen.plugin,
                "path": provider::displayed_path(screen), "fill_mode": screen.fill_mode,
            })
        })
        .collect();
    Ok(json!(current))
}

/// Materialise bundle files outside the updatable theme and pre-apply backups.
fn stable_package_file(path: &Path) -> Result<PathBuf> {
    let directory = super::storage_dir().join("assets");
    fs::create_dir_all(&directory)?;
    let mut temporary = tempfile::NamedTempFile::new_in(&directory)?;
    let mut input = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        temporary.write_all(&buffer[..count])?;
    }
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .context("Wallpaper has no file extension")?;
    ensure!(
        extension.bytes().all(|byte| byte.is_ascii_alphanumeric()),
        "Invalid wallpaper extension"
    );
    let target = directory.join(format!("{:x}.{extension}", hash.finalize()));
    if !target.exists() {
        temporary.as_file().sync_all()?;
        temporary
            .persist_noclobber(&target)
            .map_err(|error| error.error)?;
        fs::File::open(directory)?.sync_all()?;
    }
    ensure!(
        target.is_file() && !target.is_symlink(),
        "Invalid bundled wallpaper copy"
    );
    Ok(target)
}

fn apply_to_desktops(
    card: &Card,
    scaling: Option<&str>,
    before: &DesktopWallpapers,
    prepared: Option<&Path>,
) -> Result<PathBuf> {
    let original = card
        .local_path
        .as_deref()
        .context("Wallpaper media is unavailable locally")?;
    let asset = if let Source::Bundled { path } = &card.entry.source {
        let frozen = prepared
            .map(|dir| catalog::bundled_file(dir, path))
            .transpose()?;
        let source = frozen.as_deref().unwrap_or(original);
        super::download::validate_media(source, card.entry.kind)?;
        if original.starts_with(catalog::library_dir()) {
            original.to_path_buf()
        } else {
            stable_package_file(source)?
        }
    } else {
        super::download::validate_media(original, card.entry.kind)?;
        original.to_path_buf()
    };
    let selected = provider::for_kind(card.entry.kind)?.selection(&asset, scaling)?;
    let mut expected = DesktopWallpapers::new();
    for (id, old) in before {
        let mut next = selected.clone();
        next.screen = old.screen;
        if next.fill_mode.is_none() {
            next.fill_mode = Some(if old.plugin == next.plugin {
                old.fill_mode.unwrap_or(2)
            } else {
                2
            });
        }
        expected.insert(id.clone(), next);
    }
    apply_layout(&expected)?;
    Ok(asset)
}

fn apply_layout(expected: &DesktopWallpapers) -> Result<()> {
    let layout = super::draft_layout_path()?;
    if crate::field::no_apply() {
        let updated = crate::layout::with_wallpapers(&fs::read_to_string(&layout)?, expected);
        crate::gui_api::write_bytes(&layout, updated.as_bytes(), None)?;
    } else {
        for wallpaper in expected.values() {
            provider::set_wallpaper(
                wallpaper.screen.context("Plasma screen disappeared")?,
                wallpaper,
            )?;
        }
    }
    let actual = observations()?;
    ensure!(
        actual.iter().all(|(id, state)| expected
            .get(id)
            .is_some_and(|wanted| state.screen == wanted.screen))
            && super::same_wallpapers(expected, &actual),
        "Plasma did not apply the expected wallpaper to every screen"
    );
    super::persist_confirmed_wallpaper(&layout, expected)?;
    super::wait_for_wallpaper_config(&layout, expected)?;
    Ok(())
}

pub fn migrate(apply: bool) -> Result<Value> {
    let _guard = apply.then(operation::MutationGuard::acquire).transpose()?;
    let old = super::wallpaper_dir();
    let mapping = super::library::migrate(&old, apply)?;
    migrate_references(&old, mapping, apply, false)
}

pub fn migrate_library(apply: bool) -> Result<Value> {
    let _guard = apply.then(operation::MutationGuard::acquire).transpose()?;
    let former = catalog::former_library_dir();
    let old = if former.is_dir() && !former.is_symlink() {
        former
    } else {
        catalog::legacy_library_dir()
    };
    let mapping = super::library::move_library(&old, apply)?;
    migrate_references(&old, mapping, apply, true)
}

fn migrate_references(
    old: &Path,
    mapping: BTreeMap<PathBuf, PathBuf>,
    apply: bool,
    library_move: bool,
) -> Result<Value> {
    let lookup = |value: &Value| value.as_str().and_then(|path| mapping.get(Path::new(path)));
    let discovered: BTreeMap<_, _> = if library_move {
        mapping
            .iter()
            .map(|(old, new)| (catalog::discovered_id(old), new))
            .collect()
    } else {
        BTreeMap::new()
    };
    let mut writes = BTreeMap::new();
    if library_move {
        for path in super::download::published_records()? {
            let published: Value = serde_json::from_slice(&fs::read(&path)?)?;
            if let Some(target) = lookup(&published) {
                writes.insert(path, json!(target));
            }
        }
    }
    for theme in profile::list_profiles()?
        .into_iter()
        .map(|profile| profile.name)
    {
        let path = paths::theme_root()
            .join("wallpaper-catalogs")
            .join(format!("{theme}.json"));
        let mut state = remembered(&theme)?;
        let mut state_changed = false;
        let default = super::library::default_record(&theme);
        if default.is_file() {
            let mut record: Value = serde_json::from_slice(&fs::read(&default)?)?;
            let mut changed = false;
            if let Some(target) = lookup(&record["path"]) {
                record["path"] = json!(target);
                changed = true;
            }
            if let Some(target) = lookup(&record["source"]["path"]) {
                record["source"]["path"] = json!(target);
                changed = true;
            }
            if let Some(target) = record["id"].as_str().and_then(|id| discovered.get(id)) {
                record["id"] = json!(catalog::discovered_id(target));
                changed = true;
            }
            if changed {
                writes.insert(default, record);
            }
        }
        if let Some(target) = lookup(&state["displayed"]["path"]) {
            state["displayed"]["path"] = json!(target);
            state_changed = true;
        }
        if let Some(target) = state["displayed"]["id"]
            .as_str()
            .and_then(|id| discovered.get(id))
        {
            state["displayed"]["id"] = json!(catalog::discovered_id(target));
            state_changed = true;
        }
        if let Some(target) = state["id"].as_str().and_then(|id| discovered.get(id)) {
            let id = catalog::discovered_id(target);
            if let Some(kind) = [Kind::Image, Kind::Video]
                .into_iter()
                .find(|kind| kind.accepts(target))
            {
                let entry = Entry {
                    id: id.clone(),
                    title: String::new(),
                    kind,
                    source: Source::Local {
                        path: target.to_path_buf(),
                    },
                    preview: None,
                    metadata: Default::default(),
                };
                state["identity"] = json!(selection_identity(&entry)?);
            }
            state["id"] = json!(id);
            state_changed = true;
        }
        if path.is_file() {
            let mut catalog: Value = serde_json::from_slice(&fs::read(&path)?)?;
            let mut changed = false;
            if let Some(items) = catalog.get_mut("items").and_then(Value::as_array_mut) {
                for item in items {
                    if let Some(target) = lookup(&item["source"]["path"]) {
                        item["source"]["path"] = json!(target);
                        if state["id"] == item["id"] {
                            state["identity"] = json!(selection_identity(
                                &serde_json::from_value::<Entry>(item.clone())?
                            )?);
                            state_changed = true;
                        }
                        changed = true;
                    }
                }
            }
            if let Some(target) = catalog["default_id"]
                .as_str()
                .and_then(|id| discovered.get(id))
            {
                catalog["default_id"] = json!(catalog::discovered_id(target));
                changed = true;
            }
            if let Some(hidden) = catalog.get_mut("hidden").and_then(Value::as_array_mut) {
                for item in hidden {
                    if let Some(target) = item.as_str().and_then(|id| discovered.get(id)) {
                        *item = json!(catalog::discovered_id(target));
                        changed = true;
                    }
                }
            }
            if changed {
                writes.insert(path, catalog);
            }
        }
        if state_changed {
            writes.insert(remembered_path(&theme), state);
        }
    }
    let layout = super::draft_layout_path().ok();
    let mut before = None;
    let mut expected = DesktopWallpapers::new();
    if let Some(layout) = layout.as_ref().filter(|_| !mapping.is_empty()) {
        let actual = if apply {
            observations()?
        } else {
            crate::layout::desktop_wallpapers(&fs::read_to_string(layout)?)
        };
        for (id, desktop) in &actual {
            let mut next = desktop.clone();
            if desktop.plugin == super::IMAGE_PLUGIN {
                if let Some(target) = desktop
                    .image_path()
                    .and_then(|path| mapping.get(Path::new(&path)))
                {
                    next.image = Some(super::image_url(&target.to_string_lossy()));
                }
            } else if desktop.plugin == super::VIDEO_PLUGIN {
                if let Some(raw) = desktop.video_urls.as_deref() {
                    if let Ok(mut videos) = serde_json::from_str::<Vec<Value>>(raw) {
                        let mut changed = false;
                        for video in &mut videos {
                            if let Some(target) = video["filename"]
                                .as_str()
                                .map(super::image_path)
                                .and_then(|path| mapping.get(Path::new(&path)))
                            {
                                video["filename"] =
                                    json!(super::image_url(&target.to_string_lossy()));
                                changed = true;
                            }
                        }
                        if changed {
                            next.video_urls = Some(serde_json::to_string(&videos)?);
                        }
                    }
                }
            }
            if next != *desktop {
                expected.insert(id.clone(), next);
            }
        }
        before = Some(actual);
    }
    let screens = expected.len();
    let report = json!({
        "source": old, "destination": catalog::library_dir(), "applied": apply,
        "files": mapping.iter().map(|(from, to)| json!({"from": from, "to": to})).collect::<Vec<_>>(),
        "state_files": writes.keys().collect::<Vec<_>>(), "screens": screens,
    });
    if apply && (screens != 0 || !writes.is_empty()) {
        let mut files: Vec<_> = writes.keys().cloned().collect();
        if screens != 0 {
            files.extend(layout.iter().cloned());
            files.push(paths::theme_root().join("apply-journal"));
        }
        operation::with_source("wallpaper", || {
            operation::run("wallpaper-library", || {
                let id =
                    operation::current_id().context("Missing wallpaper migration operation")?;
                if let (Some(layout), Some(before)) = (&layout, &before) {
                    super::wait_for_wallpaper_config(layout, before)?;
                }
                operation::prepare_live(&paths::backups_dir().join(id), files, [])?;
                if let (Some(layout), Some(before)) = (&layout, before) {
                    if screens != 0 {
                        let saved_layout = fs::read_to_string(layout)?;
                        let mut all = before;
                        all.extend(expected);
                        apply_layout(&all)?;
                        crate::undo::record_wallpaper(&saved_layout, APPLETSRC_REL)?;
                    }
                }
                for (path, value) in writes {
                    dependency_registry::atomic_json(&path, &value)?;
                }
                Ok(())
            })
        })?;
    }
    Ok(report)
}

pub fn apply(name: Option<&str>, id: &str, scaling: Option<&str>) -> Result<Value> {
    let _guard = operation::MutationGuard::acquire()?;
    let active = profile::get_active_profile()?;
    let name = name.unwrap_or(&active);
    ensure!(
        name == active,
        "The selected wallpaper collection is no longer active"
    );
    let catalog = catalog::list(Some(name))?;
    let card = catalog
        .items
        .iter()
        .find(|card| card.entry.id == id && !card.hidden)
        .context("Unknown or hidden wallpaper")?;
    apply_card(name, card, scaling, true)
}

pub fn apply_library(id: &str) -> Result<Value> {
    let _guard = operation::MutationGuard::acquire()?;
    let card = super::library::cards(&theme_names()?)?
        .into_iter()
        .find(|card| card.entry.id == id)
        .context("Wallpaper is no longer in the library")?;
    apply_card(&library_operation_name(), &card, None, false)
}

fn library_operation_name() -> String {
    profile::get_active_profile()
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "wallpaper-library".into())
}

/// Advance through the active theme's image cards. Honour the legacy directory only
/// when a caller explicitly supplies WALLPAPER_DIR.
pub fn cycle(delta: i64) -> Result<CycleOutcome> {
    let dry = std::env::var_os("WALLPAPER_DRY_RUN").is_some() || crate::field::no_apply();
    let plasma = std::env::var_os("PLASMA_APPLETSRC")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::live_path(APPLETSRC_REL));
    let state = std::env::var_os("WALLPAPER_STATE").map(PathBuf::from);
    if std::env::var_os("WALLPAPER_DIR").is_some_and(|dir| !dir.is_empty()) {
        let files = super::list_wallpapers_in(&super::wallpaper_dir())?;
        if files.is_empty() {
            return Ok(CycleOutcome::Empty);
        }
        let state = state.unwrap_or_else(|| paths::cache_home().join("wallpaper_index"));
        let selected = &files[super::step_index(&files, &state, Some(&plasma), delta)?];
        if dry {
            return Ok(CycleOutcome::Preview(selected.clone()));
        }
        super::apply_image(selected)?;
        return Ok(CycleOutcome::Applied);
    }
    let _guard = (!dry).then(operation::MutationGuard::acquire).transpose()?;
    let theme = profile::get_active_profile()?;
    if theme.is_empty() {
        return Ok(CycleOutcome::Empty);
    }
    provider::for_kind(Kind::Image)?;
    let cards: Vec<_> = catalog::list(Some(&theme))?
        .items
        .into_iter()
        .filter(|card| card.entry.kind == Kind::Image && !card.hidden && card.local_path.is_some())
        .collect();
    if cards.is_empty() {
        return Ok(CycleOutcome::Empty);
    }
    let current = if dry {
        super::plasma_wallpaper_from(&plasma)
    } else {
        let desktops = observations()?;
        desktops
            .values()
            .find(|screen| screen.screen == Some(0))
            .or_else(|| desktops.values().next())
            .and_then(provider::displayed_path)
    };
    let state = state.unwrap_or_else(|| {
        paths::cache_home()
            .join("kolira/wallpaper-theme-cycle")
            .join(&theme)
    });
    let remembered = remembered(&theme)?;
    let cursor = fs::read_to_string(&state).ok();
    let anchor = current
        .as_deref()
        .and_then(|shown| {
            cards
                .iter()
                .position(|card| card.local_path.as_deref() == Some(Path::new(shown)))
                .or_else(|| {
                    cards.iter().position(|card| {
                        card.local_path
                            .as_deref()
                            .is_some_and(|path| super::library::same_bytes(Path::new(shown), path))
                    })
                })
        })
        .or_else(|| {
            let saved = remembered["id"].as_str();
            let cached = cursor.as_deref().map(str::trim);
            let candidates = if dry {
                [cached, saved]
            } else {
                [saved, cached]
            };
            candidates
                .into_iter()
                .flatten()
                .find_map(|id| cards.iter().position(|card| card.entry.id == id))
        })
        .unwrap_or(0);
    let card = &cards[(anchor as i64 + delta).rem_euclid(cards.len() as i64) as usize];
    let selected = if dry {
        let path = card
            .local_path
            .as_ref()
            .context("Wallpaper media is unavailable locally")?;
        CycleOutcome::Preview(path.to_string_lossy().into_owned())
    } else {
        apply_card(&theme, card, None, true)?;
        CycleOutcome::Applied
    };
    // Live Plasma is the primary anchor. A missing cache must not report a
    // failed apply after Plasma has already confirmed the transaction.
    let _ = crate::gui_api::write_bytes(&state, card.entry.id.as_bytes(), Some(0o600));
    Ok(selected)
}

pub enum CycleOutcome {
    Empty,
    Applied,
    Preview(String),
}

fn apply_card(name: &str, card: &Card, scaling: Option<&str>, remember: bool) -> Result<Value> {
    provider::for_kind(card.entry.kind)?;
    ensure!(
        card.local_path.is_some(),
        "Wallpaper media is unavailable locally"
    );
    let layout = super::draft_layout_path()?;
    let before = observations()?;
    super::wait_for_wallpaper_config(&layout, &before)?;
    let saved_layout = fs::read_to_string(&layout)?;
    operation::with_source("wallpaper", || {
        operation::run(name, || {
            let operation_id = operation::current_id().context("Missing wallpaper operation")?;
            let report = json!({
                "kind": "live", "wallpaper": true, "theme": name, "wallpaper_id": card.entry.id, "operation_id": operation_id,
            });
            operation::note_report(report.clone())?;
            let mut paths = vec![
                layout.clone(),
                paths::live_path(".config/kdeglobals"),
                paths::theme_root().join("apply-journal"),
            ];
            if remember {
                paths.push(remembered_path(name));
            }
            operation::prepare_live(&paths::backups_dir().join(&operation_id), paths, [])?;
            let file = apply_to_desktops(card, scaling, &before, None)?;
            crate::undo::record_wallpaper(&saved_layout, APPLETSRC_REL)?;
            if remember {
                record_selection(name, &card.entry, scaling, &file, true)?;
            }
            Ok(report)
        })
    })
}
