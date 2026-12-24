//! Zen Browser gradient theming.
//!
//! Zen stores its per-space theme (gradient colours, opacity, texture) inside
//! `zen-sessions.jsonlz4` — a Mozilla-flavoured LZ4 file (`mozLz40\0` magic +
//! little-endian uncompressed size + a single raw LZ4 block). The space named
//! "Space" carries a `theme` object of type `gradient`.
//!
//! A package can preserve the current gradient or provide its own settings.
//! Packages with only a palette derive a gradient from it.
//!
//! Zen must be closed before the file is written: a running Zen holds the
//! session in memory and overwrites the file on exit. When Zen is running the
//! patch is deferred to a detached child process that waits for Zen to exit.

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use anyhow::{anyhow, Context, Result};
use serde_json::{json, Value};

use crate::palette::{Palette, Variant};
use crate::{gui_api, operation::MutationGuard, paths, tracked_apps};

/// Magic header of a Mozilla LZ4 file.
const MOZ_LZ4_MAGIC: &[u8; 8] = b"mozLz40\x00";

// ─────────────────────────────────────────────────────────────────────────────
// mozLz4 read / write
// ─────────────────────────────────────────────────────────────────────────────

/// Decompress a `mozLz40` file into raw bytes.
fn moz_lz4_decompress(data: &[u8]) -> Result<Vec<u8>> {
    if data.len() < 12 || &data[..8] != MOZ_LZ4_MAGIC {
        return Err(anyhow!("not a mozLz4 file (bad magic)"));
    }
    let usize = u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize;
    let block = &data[12..];
    let decompressed =
        lz4::block::decompress(block, Some(usize as i32)).context("lz4 decompression failed")?;
    Ok(decompressed)
}

/// Compress raw bytes into a `mozLz40` file.
fn moz_lz4_compress(raw: &[u8]) -> Result<Vec<u8>> {
    let compressed = lz4::block::compress(raw, None, false).context("lz4 compression failed")?;
    let mut out = Vec::with_capacity(12 + compressed.len());
    out.extend_from_slice(MOZ_LZ4_MAGIC);
    out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    out.extend_from_slice(&compressed);
    Ok(out)
}

// ─────────────────────────────────────────────────────────────────────────────
// Path helpers
// ─────────────────────────────────────────────────────────────────────────────

fn zen_sessions_paths() -> Vec<PathBuf> {
    tracked_apps::browser_profiles(true)
        .iter()
        .map(|profile| paths::live_path(profile).join("zen-sessions.jsonlz4"))
        .filter(|path| path.is_file() && !path.is_symlink())
        .collect()
}

fn zen_is_running() -> Result<bool> {
    let mut command = Command::new("pgrep");
    command
        .args(["-x", "zen-bin|zen"])
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let status = paths::output_bounded_for(&mut command, Duration::from_secs(2))
        .and_then(|(status, _)| status.code());
    match status {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(anyhow!("Could not determine whether Zen is running")),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Gradient definition
// ─────────────────────────────────────────────────────────────────────────────

/// Optional Zen appearance settings in theme.json.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum Gradient {
    Preserve,
    Custom {
        primary: [u8; 3],
        secondary: String,
        opacity: f64,
        texture: Texture,
        texture_intensity: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Texture {
    None,
    Grain,
}

impl Gradient {
    pub(crate) fn validate(&self) -> Result<()> {
        if let Self::Custom {
            secondary,
            opacity,
            texture_intensity,
            ..
        } = self
        {
            anyhow::ensure!(
                secondary.strip_prefix('#').is_some_and(|hex| {
                    hex.len() == 8 && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                }),
                "zen_gradient.secondary must be #RRGGBBAA"
            );
            anyhow::ensure!(
                (0.0..=1.0).contains(opacity),
                "zen_gradient.opacity must be between 0 and 1"
            );
            anyhow::ensure!(
                (0.0..=1.0).contains(texture_intensity),
                "zen_gradient.texture_intensity must be between 0 and 1"
            );
        }
        Ok(())
    }
}

fn gradient_for_source(source: &Path, package: Option<&crate::theme::Package>) -> Gradient {
    if let Some(gradient) = package.and_then(|package| package.zen_gradient.clone()) {
        return gradient;
    }
    let legacy_palette;
    let palette = match package.and_then(|package| package.palette.as_ref()) {
        Some(palette) => Some(palette),
        None => {
            legacy_palette =
                crate::palette::load(&source.join(crate::palette::LIVE_PALETTE_REL)).ok();
            legacy_palette.as_ref()
        }
    };
    palette
        .map(gradient_from_palette)
        .unwrap_or(Gradient::Preserve)
}

fn gradient_from_palette(palette: &Palette) -> Gradient {
    let bg = palette.slot(0x00);
    let accent = palette.accent_rgb();
    let (texture, texture_intensity) = match palette.variant {
        Variant::Light => (Texture::Grain, 0.125),
        Variant::Dark => (Texture::None, 0.0),
    };
    Gradient::Custom {
        primary: [bg.0, bg.1, bg.2],
        secondary: format!("#{:02x}{:02x}{:02x}73", accent.0, accent.1, accent.2),
        opacity: 0.4,
        texture,
        texture_intensity,
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// JSON manipulation
// ─────────────────────────────────────────────────────────────────────────────

/// Apply only to the uniquely named default space, when it has a gradient.
fn patch_gradient_json(root: &mut Value, gradient: &Gradient) -> bool {
    let Gradient::Custom {
        primary,
        secondary,
        opacity,
        texture,
        texture_intensity,
    } = gradient
    else {
        return false;
    };
    let Some(spaces) = root.get_mut("spaces").and_then(Value::as_array_mut) else {
        return false;
    };
    let mut matches = spaces.iter_mut().filter(|space| space["name"] == "Space");
    let Some(space) = matches.next() else {
        return false;
    };
    if matches.next().is_some() || space["theme"]["type"] != "gradient" {
        return false;
    }
    let theme = &mut space["theme"];
    let previous = theme.clone();
    theme["gradientColors"] = json!([
        {
            "c": primary,
            "isCustom": false,
            "algorithm": "floating",
            "isPrimary": true,
            "lightness": "91",
            "position": {"x": 131, "y": 205},
            "type": "explicit-lightness",
        },
        {
            "c": secondary,
            "isCustom": true,
            "algorithm": "floating",
            "isPrimary": false,
            "lightness": "91",
            "position": null,
            "type": null,
        },
    ]);
    theme["opacity"] = json!(opacity);
    theme["textureType"] = json!(texture);
    theme["texture"] = json!(texture_intensity);
    *theme != previous
}

/// Read the sessions file, patch the gradient, and write it back atomically.
fn patch_sessions_file(
    path: &Path,
    spec: &Gradient,
    before_write: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let compressed =
        std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let raw = moz_lz4_decompress(&compressed)
        .with_context(|| format!("cannot decompress {}", path.display()))?;

    let mut root: Value = serde_json::from_slice(&raw)
        .with_context(|| format!("invalid JSON in {}", path.display()))?;

    if !patch_gradient_json(&mut root, spec) {
        return Ok(());
    }

    let new_raw = serde_json::to_vec(&root)?;
    let new_compressed = moz_lz4_compress(&new_raw)?;

    before_write()?;
    gui_api::write_bytes(path, &new_compressed, None)
}

// ─────────────────────────────────────────────────────────────────────────────
// Public API
// ─────────────────────────────────────────────────────────────────────────────

#[derive(serde::Serialize, serde::Deserialize)]
struct PendingGradient {
    operation: String,
    paths: Vec<PathBuf>,
    gradient: Gradient,
}

thread_local! {
    static UPDATE: RefCell<Option<Gradient>> = const { RefCell::new(None) };
}

fn pending_file() -> PathBuf {
    paths::theme_root().join("zen-gradient-pending.json")
}

pub(crate) fn discard_staged_gradient() {
    UPDATE.with(|update| update.borrow_mut().take());
}

pub(crate) fn stage_gradient(source: &Path, package: Option<&crate::theme::Package>) {
    UPDATE.with(|update| *update.borrow_mut() = Some(gradient_for_source(source, package)));
}

fn remove_pending() -> Result<()> {
    match fs::remove_file(pending_file()) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn finish_gradient(operation: &str, restore: bool) -> Result<()> {
    let update = UPDATE.with(|update| update.borrow_mut().take());
    if crate::field::no_apply() {
        return Ok(());
    }
    if restore {
        return remove_pending();
    }
    let Some(update) = update else { return Ok(()) };
    remove_pending()?;
    if matches!(update, Gradient::Preserve) {
        return Ok(());
    }
    let paths = zen_sessions_paths();
    if paths.is_empty() {
        return Ok(());
    }
    if !zen_is_running()? {
        return patch_selected_sessions(&paths, &update);
    }
    gui_api::write_bytes(
        &pending_file(),
        &serde_json::to_vec(&PendingGradient {
            operation: operation.into(),
            paths,
            gradient: update,
        })?,
        Some(0o600),
    )?;
    if let Err(error) = spawn_deferred_patch() {
        remove_pending()?;
        return Err(error);
    }
    Ok(())
}

fn patch_selected_sessions(paths: &[PathBuf], spec: &Gradient) -> Result<()> {
    let valid = zen_sessions_paths();
    for path in paths.iter().filter(|path| valid.contains(path)) {
        patch_sessions_file(path, spec, || {
            anyhow::ensure!(
                !zen_is_running()?,
                "Zen reopened before the gradient could be written"
            );
            Ok(())
        })?;
    }
    Ok(())
}

fn spawn_deferred_patch() -> Result<()> {
    let current = std::env::current_exe()?;
    let sibling = current.with_file_name("kolira");
    let exe = if sibling.is_file() {
        sibling
    } else {
        which::which("kolira").context("Could not find the Kolira CLI for the Zen worker")?
    };
    Command::new(exe)
        .arg("__zen-deferred-patch")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Failed to spawn deferred Zen patch process")?;
    Ok(())
}

pub fn run_deferred_patch() -> Result<()> {
    if crate::field::no_apply() {
        return Ok(());
    }
    let mut worker = None;
    let timeout = Duration::from_secs(600);
    let mut deadline = Instant::now() + timeout;
    let mut operation = String::new();
    let mut closed = false;
    loop {
        if let Some(_guard) = MutationGuard::try_acquire()? {
            if worker.is_none() {
                let lock = fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .read(true)
                    .write(true)
                    .open(paths::theme_root().join("zen-gradient-worker.lock"))?;
                match lock.try_lock() {
                    Ok(()) => worker = Some(lock),
                    Err(fs::TryLockError::WouldBlock) => return Ok(()),
                    Err(error) => return Err(error.into()),
                }
            }
            let pending = paths::read_optional_text(&pending_file())?;
            if let Some(pending) = pending {
                let pending: PendingGradient = serde_json::from_str(&pending)?;
                if operation != pending.operation {
                    operation = pending.operation.clone();
                    deadline = Instant::now() + timeout;
                    closed = false;
                }
                let running = zen_is_running();
                if should_write_deferred(
                    running.as_ref().ok().copied(),
                    closed,
                    Instant::now() >= deadline,
                ) {
                    pending.gradient.validate()?;
                    remove_pending()?;
                    let result = patch_selected_sessions(&pending.paths, &pending.gradient);
                    drop(worker.take());
                    return result;
                }
                if Instant::now() >= deadline || running.is_err() {
                    remove_pending()?;
                    drop(worker.take());
                    running?;
                    return Err(anyhow!("Timed out waiting for Zen to close"));
                }
                closed = !running?;
            } else {
                // Release ownership while holding the appearance lock so a
                // concurrent submission cannot be missed by both workers.
                drop(worker.take());
                return Ok(());
            }
        } else if Instant::now() >= deadline {
            return Err(anyhow!(
                "Timed out waiting for another appearance operation"
            ));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn should_write_deferred(running: Option<bool>, closed: bool, timed_out: bool) -> bool {
    running == Some(false) && closed && !timed_out
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_sessions() -> Value {
        json!({
            "lastCollected": 1,
            "tabs": [],
            "spaces": [
                {
                    "name": "Space",
                    "theme": {
                        "type": "gradient",
                        "gradientColors": [
                            {"c": [65, 232, 124], "isCustom": false, "algorithm": "floating",
                             "isPrimary": true, "lightness": "91",
                             "position": {"x": 131, "y": 205}, "type": "explicit-lightness"},
                            {"c": "#00000073", "isCustom": true, "algorithm": "floating",
                             "isPrimary": false, "lightness": "91",
                             "position": null, "type": null}
                        ],
                        "opacity": 0.4,
                        "texture": 0,
                        "textureType": "none"
                    }
                }
            ]
        })
    }

    #[test]
    fn moz_lz4_roundtrip() {
        let raw = b"hello world hello world hello world";
        let compressed = moz_lz4_compress(raw).unwrap();
        assert_eq!(&compressed[..8], MOZ_LZ4_MAGIC);
        let decompressed = moz_lz4_decompress(&compressed).unwrap();
        assert_eq!(decompressed, raw);
    }

    const GLASS: &str = include_str!("../../../../../../themes/glass/theme.json");
    const PAPER: &str = include_str!("../../../../../../themes/Paper/theme.json");
    const SAKURA: &str = include_str!("../../../../../../themes/sakura-dream/theme.json");

    #[test]
    fn bundled_gradients_follow_package_and_keep_other_spaces() {
        let source = tempfile::tempdir().unwrap();
        for (manifest, primary, texture) in [
            (SAKURA, [255, 64, 129], "none"),
            (PAPER, [245, 235, 220], "grain"),
        ] {
            let mut package: crate::theme::Package = serde_json::from_str(manifest).unwrap();
            package.name = "renamed-theme".into();
            let gradient = gradient_for_source(source.path(), Some(&package));
            let mut root = sample_sessions();
            let mut personal = root["spaces"][0].clone();
            personal["name"] = json!("Personal");
            root["spaces"]
                .as_array_mut()
                .unwrap()
                .insert(0, personal.clone());
            assert!(patch_gradient_json(&mut root, &gradient));
            assert_eq!(root["spaces"][0], personal);
            assert_eq!(
                root["spaces"][1]["theme"]["gradientColors"][0]["c"],
                json!(primary)
            );
            assert_eq!(root["spaces"][1]["theme"]["textureType"], texture);
            root["spaces"].as_array_mut().unwrap().remove(1);
            let previous = root.clone();
            assert!(!patch_gradient_json(&mut root, &gradient));
            assert_eq!(root, previous);
        }
    }

    #[test]
    fn glass_keeps_session_bytes_even_after_rename() {
        let source = tempfile::tempdir().unwrap();
        let mut package: crate::theme::Package = serde_json::from_str(GLASS).unwrap();
        package.name = "renamed-theme".into();
        let gradient = gradient_for_source(source.path(), Some(&package));
        let path = source.path().join("zen-sessions.jsonlz4");
        let raw = serde_json::to_vec(&sample_sessions()).unwrap();
        let before = moz_lz4_compress(&raw).unwrap();
        fs::write(&path, &before).unwrap();
        patch_sessions_file(&path, &gradient, || Ok(())).unwrap();
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn deferred_patch_requires_a_confirmed_exit_before_deadline() {
        assert!(should_write_deferred(Some(false), true, false));
        assert!(!should_write_deferred(Some(false), false, false));
        assert!(!should_write_deferred(Some(true), true, false));
        assert!(!should_write_deferred(None, true, false));
        assert!(!should_write_deferred(Some(false), true, true));
    }

    #[test]
    fn palette_profile_derives_from_palette() {
        let p = crate::palette::parse_base16(
            "scheme: \"Test\"\nvariant: dark\n\
             base00: \"#1a1a2e\"\nbase01: \"#16213e\"\nbase02: \"#0f3460\"\n\
             base03: \"#533483\"\nbase04: \"#e94560\"\nbase05: \"#eee2dc\"\n\
             base06: \"#f5f5f5\"\nbase07: \"#ffffff\"\nbase08: \"#e94560\"\n\
             base09: \"#f39c12\"\nbase0A: \"#f1c40f\"\nbase0B: \"#2ecc71\"\n\
             base0C: \"#1abc9c\"\nbase0D: \"#3498db\"\nbase0E: \"#9b59b6\"\n\
             base0F: \"#e74c3c\"\naccent: \"#e94560\"\n",
            "test",
        )
        .unwrap();
        let source = tempfile::tempdir().unwrap();
        let package = crate::theme::Package {
            palette: Some(p),
            ..Default::default()
        };
        let mut root = sample_sessions();
        let gradient = gradient_for_source(source.path(), Some(&package));
        assert!(patch_gradient_json(&mut root, &gradient));
        let theme = &root["spaces"][0]["theme"];
        assert_eq!(theme["gradientColors"][0]["c"], json!([26, 26, 46]));
        assert!(theme["gradientColors"][1]["c"]
            .as_str()
            .unwrap()
            .starts_with("#e94560"));
        assert_eq!(theme["textureType"], "none");
    }

    #[test]
    fn full_file_roundtrip() {
        let root = sample_sessions();
        let raw = serde_json::to_vec(&root).unwrap();
        let compressed = moz_lz4_compress(&raw).unwrap();
        let decompressed = moz_lz4_decompress(&compressed).unwrap();
        let back: Value = serde_json::from_slice(&decompressed).unwrap();
        assert_eq!(root, back);
    }
}
