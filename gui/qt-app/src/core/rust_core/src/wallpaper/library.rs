use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::catalog::{self, Card, Entry, Kind, Source};
use crate::{paths, profile};

fn digest(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

pub(super) fn same_bytes(path: &Path, source: &Path) -> bool {
    path == source
        || (fs::metadata(path)
            .ok()
            .zip(fs::metadata(source).ok())
            .is_some_and(|(a, b)| a.is_file() && b.is_file() && a.len() == b.len())
            && digest(path)
                .ok()
                .zip(digest(source).ok())
                .is_some_and(|(a, b)| a == b))
}

fn target_in(directory: &Path, source: &Path) -> Result<PathBuf> {
    let name = source.file_name().context("Wallpaper has no file name")?;
    target_named(directory, source, Path::new(name))
}

fn target_named(directory: &Path, source: &Path, filename: &Path) -> Result<PathBuf> {
    let name = filename.file_name().context("Wallpaper has no file name")?;
    let target = directory.join(name);
    if !target.is_symlink() && (!target.exists() || same_bytes(&target, source)) {
        return Ok(target);
    }
    let stem = filename.file_stem().unwrap_or(name).to_string_lossy();
    let extension = filename
        .extension()
        .context("Wallpaper has no extension")?
        .to_string_lossy();
    let hash = digest(source)?;
    for suffix in 0.. {
        let target = directory.join(format!("{stem}-{}-{suffix}.{extension}", &hash[..12]));
        if !target.is_symlink() && (!target.exists() || same_bytes(&target, source)) {
            return Ok(target);
        }
    }
    unreachable!()
}

pub(crate) fn default_target(name: &str, source: &Path) -> Result<PathBuf> {
    let directory = theme_folder(name, Path::new("default"))?;
    target_in(&directory, source)
}

pub(super) fn theme_folder(name: &str, relative: &Path) -> Result<PathBuf> {
    paths::validate_profile_name(name)?;
    let mut dir = catalog::library_dir().join(name);
    ensure!(
        !dir.is_symlink(),
        "Linked wallpaper folder: {}",
        dir.display()
    );
    for part in relative.components() {
        let std::path::Component::Normal(part) = part else {
            anyhow::bail!("Invalid wallpaper folder");
        };
        dir.push(part);
        ensure!(
            !dir.is_symlink(),
            "Linked wallpaper folder: {}",
            dir.display()
        );
    }
    Ok(dir)
}

pub(super) fn folder(kind: Kind, download: bool, default: bool) -> &'static Path {
    Path::new(match (kind, download, default) {
        (_, _, true) => "default",
        (Kind::Video, true, false) => "video/download",
        (Kind::Video, false, false) => "video",
        (Kind::Image, true, false) => "download",
        (Kind::Image, false, false) => "",
    })
}

fn copy_in(directory: &Path, source: &Path) -> Result<PathBuf> {
    let name = source.file_name().context("Wallpaper has no file name")?;
    copy_named(directory, source, Path::new(name))
}

pub(super) fn copy_named(directory: &Path, source: &Path, name: &Path) -> Result<PathBuf> {
    fs::create_dir_all(directory)?;
    let target = target_named(directory, source, name)?;
    if target.is_file() {
        return Ok(target);
    }
    let mut temp = tempfile::NamedTempFile::new_in(directory)?;
    io::copy(&mut File::open(source)?, &mut temp)?;
    temp.as_file().sync_all()?;
    match temp.persist_noclobber(&target) {
        Ok(_) => Ok(target),
        Err(error)
            if error.error.kind() == io::ErrorKind::AlreadyExists
                && same_bytes(&target, source) =>
        {
            Ok(target)
        }
        Err(error) => Err(error.error.into()),
    }
}

pub(super) fn publish(temp: tempfile::NamedTempFile, name: &Path) -> Result<PathBuf> {
    let parent = temp.path().parent().context("Wallpaper has no parent")?;
    let target = target_named(parent, temp.path(), name)?;
    if !target.is_file() {
        temp.persist_noclobber(&target)
            .map_err(|error| error.error)?;
        File::open(target.parent().context("Wallpaper has no parent")?)?.sync_all()?;
    }
    Ok(target)
}

pub(super) fn copy_default(name: &str, source: &Path) -> Result<PathBuf> {
    let target = default_target(name, source)?;
    copy_in(target.parent().context("Wallpaper has no parent")?, source)
}

#[derive(Deserialize, Serialize)]
struct DefaultCopy {
    id: String,
    source: Source,
    path: PathBuf,
}

pub(super) fn default_record(name: &str) -> PathBuf {
    paths::theme_root()
        .join("wallpaper-default-copies")
        .join(format!("{name}.json"))
}

fn relocation_target(relative: &Path) -> Result<PathBuf> {
    let mut path = catalog::library_dir();
    ensure!(
        !path.is_symlink(),
        "Linked wallpaper library: {}",
        path.display()
    );
    for part in relative.components() {
        let std::path::Component::Normal(part) = part else {
            anyhow::bail!("Invalid wallpaper folder");
        };
        path.push(part);
        ensure!(
            !path.is_symlink(),
            "Linked wallpaper folder: {}",
            path.display()
        );
    }
    Ok(path)
}

/// Retain the organised tree while leaving any files already in Kolira in place.
pub(super) fn move_library(old: &Path, apply: bool) -> Result<BTreeMap<PathBuf, PathBuf>> {
    let root = catalog::library_dir();
    let mut mapping = BTreeMap::new();
    for source in media_files(old)?
        .into_keys()
        .filter(|path| !path.starts_with(&root))
    {
        let relative = source.strip_prefix(old)?;
        let parent = relative.parent().context("Wallpaper has no parent")?;
        let directory = relocation_target(parent)?;
        let target = if apply {
            copy_in(&directory, &source)?
        } else {
            target_in(&directory, &source)?
        };
        mapping.insert(source, target);
    }
    Ok(mapping)
}

pub(super) fn recorded_default(name: &str, entry: &Entry) -> Option<PathBuf> {
    let record: DefaultCopy = serde_json::from_slice(&fs::read(default_record(name)).ok()?).ok()?;
    let directory = theme_folder(name, Path::new("default")).ok()?;
    let former = catalog::library_dir().join(name);
    (record.id == entry.id
        && record.source == entry.source
        && matches!(record.path.parent(), Some(parent) if parent == directory || parent == former)
        && !directory.is_symlink()
        && !record.path.is_symlink()
        && record.path.is_file())
    .then_some(record.path)
}

pub(super) fn sync_entry_default(name: &str, entry: &Entry, source: &Path) -> Result<()> {
    let path = copy_default(name, source)?;
    if !matches!(entry.source, Source::Bundled { .. })
        && recorded_default(name, entry).as_ref() != Some(&path)
    {
        crate::dependency_registry::atomic_json(
            &default_record(name),
            &DefaultCopy {
                id: entry.id.clone(),
                source: entry.source.clone(),
                path,
            },
        )?;
    }
    Ok(())
}

pub(crate) fn sync_theme(name: &str) -> Result<()> {
    let cards = catalog::list(Some(name))?;
    for card in cards.items.iter().filter(|card| !card.hidden) {
        let default = cards.default_id.as_ref() == Some(&card.entry.id);
        match &card.entry.source {
            Source::Remote { .. } => {
                super::download::materialize_existing(name, &card.entry, default)?
            }
            _ => {
                if let Some(path) = &card.local_path {
                    if default {
                        sync_entry_default(name, &card.entry, path)?;
                    } else if matches!(card.entry.source, Source::Bundled { .. }) || card.user {
                        copy_entry(name, card.entry.kind, path)?;
                    }
                }
            }
        }
    }
    Ok(())
}

pub(super) fn copy_entry(name: &str, kind: Kind, source: &Path) -> Result<PathBuf> {
    let root = theme_folder(name, Path::new(""))?;
    if source.starts_with(root) {
        return Ok(source.to_path_buf());
    }
    copy_in(&theme_folder(name, folder(kind, false, false))?, source)
}

pub(super) fn entry_copy(name: &str, kind: Kind, source: &Path) -> Option<PathBuf> {
    let dir = theme_folder(name, folder(kind, false, false)).ok()?;
    let path = target_in(&dir, source).ok()?;
    path.is_file().then_some(path)
}

/// The installed package is already usable when copying to the library fails.
pub(crate) fn sync_after_publish(name: &str) {
    if let Err(error) = sync_theme(name) {
        eprintln!(
            "Warning: could not sync wallpapers for {name}: {error:#}; retry with kolira wallpaper sync-library {name}"
        );
    }
}

pub(crate) fn sync_library(name: Option<&str>) -> Result<Vec<String>> {
    let _guard = crate::operation::MutationGuard::acquire()?;
    let names = match name {
        Some(name) => vec![name.to_owned()],
        None => profile::list_profiles()?
            .into_iter()
            .map(|profile| profile.name)
            .collect(),
    };
    for name in &names {
        sync_theme(name).with_context(|| format!("Could not sync wallpapers for {name}"))?;
    }
    Ok(names)
}

pub(super) fn media_files(root: &Path) -> Result<BTreeMap<PathBuf, Kind>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let entries = match fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            if entry.file_type().is_ok_and(|file| file.is_dir()) {
                pending.push(path);
            } else if path.is_file() {
                if let Some(kind) = [Kind::Image, Kind::Video]
                    .into_iter()
                    .find(|kind| kind.accepts(&path))
                {
                    files.insert(path, kind);
                }
            }
        }
    }
    Ok(files)
}

pub(super) fn cards(themes: &[String]) -> Result<Vec<Card>> {
    let mut registered = BTreeMap::new();
    let mut hidden = BTreeSet::new();
    let mut catalog_cards = Vec::new();
    for name in themes {
        if let Ok(catalog) = catalog::list(Some(name)) {
            for mut card in catalog.items {
                let Some(path) = card.local_path.clone() else {
                    continue;
                };
                if card.hidden {
                    hidden.insert(path);
                    continue;
                }
                registered.insert(path, (card.entry.title.clone(), card.poster_path.clone()));
                card.entry.id = format!("theme:{name}:{}", card.entry.id);
                catalog_cards.push(card);
            }
        }
    }
    let mut cards = Vec::new();
    let mut canonical = BTreeSet::new();
    let mut by_size = BTreeMap::<u64, (Option<PathBuf>, BTreeSet<String>)>::new();
    let mut unique = |card: Card| {
        let Some(path) = card
            .local_path
            .as_ref()
            .and_then(|path| path.canonicalize().ok())
        else {
            return;
        };
        if !canonical.insert(path.clone()) {
            return;
        }
        let Ok(size) = fs::metadata(&path).map(|file| file.len()) else {
            return;
        };
        // Fingerprint blobs that can coincide. The first file of a size is
        // hashed only if another file of the same size is encountered.
        match by_size.entry(size) {
            std::collections::btree_map::Entry::Vacant(bucket) => {
                bucket.insert((Some(path), BTreeSet::new()));
            }
            std::collections::btree_map::Entry::Occupied(mut bucket) => {
                let (first, hashes) = bucket.get_mut();
                if let Some(hash) = first.take().and_then(|first| digest(&first).ok()) {
                    hashes.insert(hash);
                }
                if digest(&path).is_ok_and(|hash| !hashes.insert(hash)) {
                    return;
                }
            }
        }
        cards.push(card);
    };
    for (path, kind) in media_files(&catalog::library_dir())? {
        if hidden.contains(&path) && !registered.contains_key(&path) {
            continue;
        }
        let id = format!(
            "library-{}",
            crate::share::sha256_hex(path.as_os_str().as_encoded_bytes())
        );
        let (title, poster_path) = registered.remove(&path).unwrap_or_else(|| {
            (
                path.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                (kind == Kind::Image).then(|| path.clone()),
            )
        });
        unique(Card {
            entry: Entry {
                id,
                title,
                kind,
                source: Source::Local { path: path.clone() },
                preview: None,
                metadata: Default::default(),
            },
            user: false,
            hidden: false,
            poster_path,
            local_path: Some(path),
            download: None,
        });
    }
    for card in catalog_cards {
        unique(card);
    }
    Ok(cards)
}

/// Copy the former picker folder into the library and return the path mapping.
pub(super) fn migrate(source: &Path, apply: bool) -> Result<BTreeMap<PathBuf, PathBuf>> {
    let root = catalog::library_dir();
    let Ok(canonical_source) = source.canonicalize() else {
        return Ok(BTreeMap::new());
    };
    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.clone());
    if canonical_source == canonical_root {
        return Ok(BTreeMap::new());
    }
    ensure!(
        !canonical_root.starts_with(&canonical_source),
        "The old wallpaper directory contains the new library"
    );
    let mut copied = BTreeMap::new();
    let mut existing = BTreeMap::new();
    for path in media_files(&root)?.into_keys() {
        if let Ok(hash) = digest(&path) {
            existing.entry(hash).or_insert(path);
        }
    }
    for path in media_files(source)?.into_keys() {
        let hash = digest(&path)?;
        let target = match existing.get(&hash) {
            Some(found) => found.clone(),
            None if apply => copy_in(&root, &path)?,
            None => target_in(&root, &path)?,
        };
        existing.insert(hash, target.clone());
        copied.insert(path, target);
    }
    Ok(copied)
}
