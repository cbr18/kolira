//! Quick Switch — preferences and the cheap theme feed for the overlay.
//!
//! The overlay is a separate process (`kolira-quick-switch`). It must open
//! fast, so it must not pay for the full theme summary: `card` reads
//! `theme.json` and the theme's own wallpaper and nothing else — no icon
//! probing, no directory walk, no Live reads. `profile.summaries` stays the
//! source for the focused card.
//!
//! Preferences live in `app-preferences.json` as a top-level
//! `"quick_switch"` object, the same way `automation` does. Keeping them out
//! of `settings_defaults()` matters: the main GUI holds one `AppSettings`
//! snapshot and sends it back on every Save, so a key stored there can be
//! clobbered by a stale copy from a second process.

use std::{fs, path::Path, process::Command, time::UNIX_EPOCH};

use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};

/// Used when the user never chose a shortcut.
pub const DEFAULT_HOTKEY: &str = "Meta+K";
/// The desktop entry whose `[services][…]` group holds the shortcut.
pub const HOTKEY_APP: &str = "kolira-quick-switch.desktop";
const WALLPAPER_HOTKEY_APP: &str = "kolira-wallpaper-quick-switch.desktop";
const WALLPAPER_DEFAULT_HOTKEY: &str = "Meta+Shift+K";
/// `voxtype-toggle` currently owns `Meta+K`; it moves aside on the first
/// Quick Switch enable.
const VOXTYPE_APP: &str = "voxtype-toggle.desktop";
const VOXTYPE_FALLBACK_HOTKEY: &str = "Meta+Shift+K";
const META_K: [i32; 4] = [0x10000000 | b'K' as i32, 0, 0, 0];
const META_SHIFT_K: [i32; 4] = [0x12000000 | b'K' as i32, 0, 0, 0];

const SHAPES: &[&str] = &["rectangle", "rounded", "parallelogram"];
const SPEEDS: &[&str] = &["fast", "standard", "smooth"];
const REDUCED_MOTION: &[&str] = &["system", "on", "off"];

pub(crate) fn apply(name: &str) -> Result<Value> {
    use crate::{operation, paths, profile, theme};

    let dir = paths::profile_dir(name)?;
    let Some(_guard) = operation::MutationGuard::try_acquire()? else {
        return Ok(json!({"outcome": "busy"}));
    };
    anyhow::ensure!(dir.is_dir() && !dir.is_symlink(), "Theme not found: {name}");
    let package = theme::is_package(&dir);
    let (missing, dependencies) = if package {
        (theme::check(name)?, theme::needed(name)?)
    } else {
        (profile::missing_legacy_resources(&dir), Vec::new())
    };
    if !missing.is_empty() || !dependencies.is_empty() {
        return Ok(json!({
            "outcome": "attention", "missing": missing, "dependencies": dependencies
        }));
    }

    let report = operation::with_source("gui", || {
        if package {
            Ok(serde_json::to_value(theme::apply_checked(name)?)?)
        } else {
            let backup = profile::apply_profile_cli(name, None)?;
            Ok(json!({"backup": backup, "operation_id": operation::last_attempt_id()}))
        }
    })?;
    Ok(json!({"outcome": "applied", "report": report}))
}

pub fn defaults() -> Value {
    json!({
        "enabled": false,
        "hotkey": DEFAULT_HOTKEY,
        "wallpaper_hotkey": "",
        "wallpaper_shortcut_conflict": false,
        "card_shape": "rounded",
        "card_scale": 1.0,
        "dim": 0.72,
        "glow": true,
        "animation_speed": "standard",
        "apply_animation": true,
        "reduced_motion": "system",
    })
}

fn read_settings() -> Map<String, Value> {
    fs::read_to_string(crate::paths::settings_file())
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default()
}

/// Stored Quick Switch object merged over the defaults (unknown keys kept).
fn stored() -> Value {
    let mut result = defaults();
    if let Some(Value::Object(values)) = read_settings().get("quick_switch").cloned() {
        for (key, value) in values {
            result[key] = value;
        }
    }
    result
}

pub fn get() -> Value {
    stored()
}

fn check_card_shape(value: &str) -> Result<()> {
    if SHAPES.contains(&value) {
        Ok(())
    } else {
        bail!(
            "Unknown card shape {value:?} (known: {})",
            SHAPES.join(", ")
        )
    }
}

fn check_speed(value: &str) -> Result<()> {
    if SPEEDS.contains(&value) {
        Ok(())
    } else {
        bail!(
            "Unknown animation speed {value:?} (known: {})",
            SPEEDS.join(", ")
        )
    }
}

fn check_reduced_motion(value: &str) -> Result<()> {
    if REDUCED_MOTION.contains(&value) {
        Ok(())
    } else {
        bail!(
            "Unknown reduced-motion mode {value:?} (known: {})",
            REDUCED_MOTION.join(", ")
        )
    }
}

/// KDE shortcut syntax (`Meta+K`, `Ctrl+Shift+T`, `none`).
pub fn valid_hotkey(key: &str) -> bool {
    let key = key.trim();
    if key.is_empty() || key.eq_ignore_ascii_case("none") || key == "-" {
        return true;
    }
    let (modifiers, main_key) = match key.strip_suffix("++") {
        Some(modifiers) => (Some(modifiers), "+"),
        None if key == "+" => (None, "+"),
        None => key
            .rsplit_once('+')
            .map_or((None, key), |(modifiers, key)| (Some(modifiers), key)),
    };
    !main_key.trim().is_empty()
        && modifiers.is_none_or(|modifiers| {
            modifiers.split('+').all(|modifier| {
                matches!(
                    modifier.trim().to_ascii_lowercase().as_str(),
                    "meta" | "alt" | "ctrl" | "control" | "shift" | "num"
                )
            })
        })
}

/// Validate and merge `update` into the stored object.
fn validate(update: &Map<String, Value>) -> Result<()> {
    for (key, value) in update {
        match key.as_str() {
            "enabled" | "glow" | "apply_animation" | "wallpaper_shortcut_conflict" => {
                if !value.is_boolean() {
                    bail!("Invalid quick_switch.{key}: expected bool");
                }
            }
            "hotkey" | "wallpaper_hotkey" => {
                let Some(key_text) = value.as_str() else {
                    bail!("Invalid quick_switch.{key}: expected string");
                };
                if !valid_hotkey(key_text) {
                    bail!("Invalid shortcut {key_text:?}");
                }
            }
            "card_shape" => check_card_shape(str_value(value, key)?)?,
            "animation_speed" => check_speed(str_value(value, key)?)?,
            "reduced_motion" => check_reduced_motion(str_value(value, key)?)?,
            "card_scale" => {
                let number = value
                    .as_f64()
                    .filter(|n| (0.8..=1.2).contains(n))
                    .ok_or_else(|| {
                        anyhow::anyhow!("Invalid quick_switch.{key}: expected 0.8–1.2")
                    })?;
                let _ = number;
            }
            "dim" => {
                let number = value
                    .as_f64()
                    .filter(|n| (0.0..=1.0).contains(n))
                    .ok_or_else(|| {
                        anyhow::anyhow!("Invalid quick_switch.{key}: expected 0.0–1.0")
                    })?;
                let _ = number;
            }
            _ => {}
        }
    }
    Ok(())
}

fn str_value<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    value
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("Invalid quick_switch.{key}: expected string"))
}

/// Store `update` (other preferences and unknown keys are kept).
pub fn set(update: &Value) -> Result<Value> {
    let update = update
        .as_object()
        .context("quick_switch update must be an object")?;
    validate(update)?;

    let _lock = crate::gui_api::lock_file(&crate::paths::theme_root().join("preferences.lock"))?;
    store(update)
}

/// The caller holds preferences.lock.
fn store(update: &Map<String, Value>) -> Result<Value> {
    let mut settings = read_settings();
    let mut current = settings
        .get("quick_switch")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (key, value) in update {
        current.insert(key.clone(), value.clone());
    }
    let merged = Value::Object(current);
    // Defaults fill what the user never touched, so the answer is complete.
    let mut result = defaults();
    if let Value::Object(values) = &merged {
        for (key, value) in values {
            result[key] = value.clone();
        }
    }
    settings.insert("quick_switch".into(), merged);
    crate::gui_api::write_bytes(
        &crate::paths::settings_file(),
        &(serde_json::to_string_pretty(&Value::Object(settings))? + "\n").into_bytes(),
        Some(0o600),
    )?;
    Ok(result)
}

/// Where the cached, downscaled wallpaper for a card lives.
fn thumb_path(name: &str, source: &Path) -> Option<std::path::PathBuf> {
    let metadata = fs::metadata(source).ok()?;
    let stamp = metadata
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let dir = crate::paths::cache_home()
        .join("kolira")
        .join("quick-switch")
        .join("thumbs");
    Some(dir.join(format!("{}-{}-{}.jpg", name, metadata.len(), stamp)))
}

/// Downscaled wallpaper for one card, cached on disk.
///
/// Cards only paint ~640×520, so decoding a 4K wallpaper on every open is
/// what made the overlay feel slow. The first call renders a small JPEG with
/// ImageMagick (the same external tool the wallpaper picker uses); later
/// calls and later processes just read it.
pub fn thumbnail(name: &str) -> Result<Value> {
    let dir = crate::paths::profile_dir(name)?;
    let package = crate::theme::load(&dir)?;
    let relative = package
        .wallpaper
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("theme {name:?} has no wallpaper"))?;
    let preview = crate::bundle_view::preview_image(&dir, &dir.join(relative))
        .ok_or_else(|| anyhow::anyhow!("wallpaper of {name:?} is not readable"))?;
    let source = std::path::PathBuf::from(preview["path"].as_str().unwrap_or_default());
    let cached = thumb_path(name, &source)
        .ok_or_else(|| anyhow::anyhow!("cannot read the wallpaper metadata"))?;
    if cached.is_file() {
        return Ok(json!({"path": cached, "revision": preview["revision"]}));
    }
    if let Some(parent) = cached.parent() {
        fs::create_dir_all(parent)?;
    }
    let temporary = cached.with_extension("tmp.jpg");
    let output = std::process::Command::new("magick")
        .arg(&source)
        .args(["-auto-orient", "-resize", "720x", "-quality", "82"])
        .arg(&temporary)
        .output()
        .context("cannot run magick for the card thumbnail")?;
    if !output.status.success() {
        let _ = fs::remove_file(&temporary);
        bail!(
            "magick failed for {name:?}: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    fs::rename(&temporary, &cached).context("cannot store the card thumbnail")?;
    Ok(json!({"path": cached, "revision": preview["revision"]}))
}

/// One carousel card: palette, wallpaper and nothing that needs a probe.
fn card(name: &str, dir: &Path, active: &str) -> Result<Value> {
    let package = if crate::theme::is_package(dir) {
        Some(crate::theme::load(dir)?)
    } else {
        None
    };
    let base = crate::field::Base::Snapshot(dir.to_path_buf());
    let read = |id: &str| -> Value {
        let Some(definition) = crate::field::field(id) else {
            return Value::Null;
        };
        let raw = match &package {
            Some(package) => package.values.get(id).cloned(),
            None => crate::field::read_raw(definition, &base),
        };
        raw.and_then(|value| crate::field::coerce(definition, value))
            .unwrap_or(Value::Null)
    };
    let display = |id: &str| {
        let value = read(id);
        if value.is_null() {
            String::new()
        } else if crate::field::field(id).is_some_and(|f| f.kind == "color") {
            crate::field::color_hex(&value)
        } else {
            crate::field::value_str(&value)
        }
    };
    let accent = {
        let accent = display("accent_color");
        if accent.is_empty() {
            display("selection_bg")
        } else {
            accent
        }
    };
    // What the card actually paints: with an accent taken from the wallpaper
    // the selection colour is the effective one (same rule as the gallery).
    let preview_accent = if read("accent_from_wallpaper") == Value::Bool(true) || accent.is_empty()
    {
        display("selection_bg")
    } else {
        accent.clone()
    };
    let window_bg = display("window_bg");
    let view_bg = display("view_bg");
    let text_color = display("text_color");
    let window_opacity = (read("translucency_enabled") == Value::Bool(true))
        .then(|| {
            read("translucency_inactive")
                .as_f64()
                .map(|n| n.clamp(0.0, 100.0) / 100.0)
        })
        .flatten();
    let radius = (display("decoration_library") == "org.kde.klassy")
        .then(|| read("klassy_radius").as_f64().map(|n| n.clamp(0.0, 48.0)))
        .flatten();
    let font = |id: &str| {
        let spec = display(id);
        let mut values = spec.split(',');
        let family = values.next().filter(|item| !item.is_empty());
        let points = values
            .next()
            .and_then(|item| item.parse::<f64>().ok())
            .filter(|size| (4.0..=72.0).contains(size));
        json!({"family":family,"points":points})
    };
    let swatches: Vec<String> = [
        window_bg.clone(),
        view_bg.clone(),
        preview_accent.clone(),
        text_color.clone(),
    ]
    .into_iter()
    .filter(|colour| !colour.is_empty())
    .collect();
    let palette = package
        .as_ref()
        .and_then(|package| package.palette.as_ref());
    let preview = package
        .as_ref()
        .and_then(|package| package.wallpaper.as_deref())
        .and_then(|relative| crate::bundle_view::preview_image(dir, &dir.join(relative)));
    // Already rendered and cached: free. Missing → the controller asks for it
    // once, in the background.
    let thumb_path = preview
        .as_ref()
        .and_then(|preview| preview["path"].as_str())
        .and_then(|path| thumb_path(name, Path::new(path)))
        .filter(|path| path.is_file());
    Ok(json!({
        "name": name,
        "active": name == active,
        "accent": preview_accent.clone(),
        "swatches": swatches,
        "previewColors": {
            "window": window_bg,
            "view": view_bg,
            "accent": preview_accent,
            "text": text_color,
        },
        "previewStyle": {
            "windowOpacity": window_opacity,
            "terminalOpacity": read("kitty_opacity").as_f64().map(|n| n.clamp(0.0, 1.0)),
            "radius": radius,
            "font": font("ui_font"),
            "titleFont": font("title_font"),
        },
        "iconTheme": display("icon_theme"),
        "variant": palette
            .map(|palette| match palette.variant {
                crate::palette::Variant::Dark => "dark",
                crate::palette::Variant::Light => "light",
            })
            .unwrap_or_default(),
        "paletteName": palette.map(|palette| palette.name.clone()).unwrap_or_default(),
        "wallpaperName": preview
            .as_ref()
            .and_then(|preview| preview["path"].as_str())
            .and_then(|path| {
                Path::new(path)
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
            }),
        "thumbPath": thumb_path.map(|path| path.to_string_lossy().to_string()),
        "preview": preview,
        "hasPreview": preview.is_some(),
    }))
}

/// The whole feed: every theme directory, cheapest-first data.
pub fn cards() -> Result<Value> {
    let active = crate::profile::get_active_profile().unwrap_or_default();
    let root = crate::paths::profiles_dir();
    let mut themes = Vec::new();
    if root.is_dir() {
        for entry in fs::read_dir(&root)?.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if crate::paths::validate_profile_name(&name).is_err() {
                continue;
            }
            match card(&name, &entry.path(), &active) {
                Ok(card) => themes.push(card),
                // A broken theme must not empty the carousel.
                Err(error) => themes.push(json!({"name": name, "error": error.to_string()})),
            }
        }
    }
    themes.sort_by(|a, b| {
        a["name"]
            .as_str()
            .unwrap_or_default()
            .cmp(b["name"].as_str().unwrap_or_default())
    });
    Ok(json!({"themes": themes, "active": active}))
}

/// The shortcut KDE shows in `[services][…]` groups.
fn launch_key(key: &str) -> String {
    let key = key.trim();
    if key.is_empty() || key.eq_ignore_ascii_case("none") || key == "-" {
        "none".to_string()
    } else {
        key.to_string()
    }
}

fn shortcut_file() -> std::path::PathBuf {
    crate::paths::config_home().join("kglobalshortcutsrc")
}

fn write_shortcut(app: &str, key: &str) -> Result<()> {
    let output = std::process::Command::new("kwriteconfig6")
        .arg("--file")
        .arg("kglobalshortcutsrc")
        .arg("--group")
        .arg("services")
        .arg("--group")
        .arg(app)
        .arg("--key")
        .arg("_launch")
        .arg(key)
        .output()
        .context("cannot run kwriteconfig6")?;
    if !output.status.success() {
        bail!(
            "kwriteconfig6 failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

fn current_shortcut(app: &str) -> String {
    let output = std::process::Command::new("kreadconfig6")
        .arg("--file")
        .arg("kglobalshortcutsrc")
        .arg("--group")
        .arg("services")
        .arg("--group")
        .arg(app)
        .arg("--key")
        .arg("_launch")
        .output()
        .ok();
    output
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .unwrap_or_default()
}

fn back_up_shortcut_file() -> Result<()> {
    let source = shortcut_file();
    if !source.is_file() {
        return Ok(());
    }
    let dir = crate::paths::backups_dir().join("kglobalshortcutsrc");
    fs::create_dir_all(&dir)?;
    let mut backup = tempfile::Builder::new()
        .prefix("kglobalshortcutsrc.")
        .tempfile_in(dir)?;
    std::io::copy(&mut fs::File::open(source)?, &mut backup)?;
    backup.keep()?;
    Ok(())
}

type KeySequence = [i32; 4];

fn accelerator(method: &str, signature: &str, args: &[String]) -> Result<Value> {
    accelerator_call(
        "/kglobalaccel",
        "org.kde.KGlobalAccel",
        method,
        signature,
        args,
    )
}

fn accelerator_call(
    path: &str,
    interface: &str,
    method: &str,
    signature: &str,
    args: &[String],
) -> Result<Value> {
    let mut command = Command::new("busctl");
    command.args([
        "--user",
        "--timeout=2s",
        "--json=short",
        "call",
        "org.kde.kglobalaccel",
        path,
        interface,
        method,
    ]);
    if !signature.is_empty() {
        command.arg(signature);
    }
    let output = command
        .args(args)
        .output()
        .context("Cannot contact Plasma's global shortcuts service")?;
    if !output.status.success() {
        bail!(
            "Plasma's global shortcuts service failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    if output.stdout.is_empty() {
        return Ok(Value::Null);
    }
    let reply: Value = serde_json::from_slice(&output.stdout)?;
    Ok(reply["data"][0].clone())
}

fn action(app: &str) -> Vec<String> {
    ["4", app, "_launch", "", ""].map(str::to_owned).into()
}

fn shortcut_keys(app: &str) -> Result<Vec<KeySequence>> {
    // busctl represents each D-Bus (ai) struct as a one-element array.
    let keys: Vec<(KeySequence,)> =
        serde_json::from_value(accelerator("shortcutKeys", "as", &action(app))?)?;
    Ok(keys.into_iter().map(|(key,)| key).collect())
}

pub fn release_legacy_wallpaper_shortcut() -> Result<Value> {
    let app = "net.local.wallpaper-picker.desktop";
    let key = [0x10000058, 0, 0, 0]; // Qt::META | Qt::Key_X
    let mut keys = shortcut_keys(app)?;
    if !keys.contains(&key) {
        return Ok(json!({"released": false}));
    }
    if shortcut_keys(WALLPAPER_HOTKEY_APP)?.is_empty() || !shortcut_is_active(WALLPAPER_HOTKEY_APP)?
    {
        bail!("Activate Wallpaper Quick Switch before releasing Win+X");
    }
    keys.retain(|registered| registered != &key);
    assign_shortcut(app, &keys)?;
    Ok(json!({"released": true}))
}

fn key_args(key: &KeySequence) -> Vec<String> {
    std::iter::once("4".into())
        .chain(key.iter().map(i32::to_string))
        .collect()
}

fn shortcut_available(app: &str, key: &KeySequence) -> Result<bool> {
    let mut args = key_args(key);
    args.push(app.into());
    accelerator("globalShortcutAvailable", "(ai)s", &args)?
        .as_bool()
        .context("Invalid shortcut availability reply from Plasma")
}

fn register_shortcut_action(app: &str) -> Result<()> {
    let register = || {
        accelerator("doRegister", "as", &action(app))?;
        accelerator("getComponent", "s", &[app.into()])?;
        Ok(())
    };
    if register().is_ok() {
        return Ok(());
    }

    // On a clean install KWin can still have its previous application cache.
    let mut rebuild = Command::new("kbuildsycoca6");
    rebuild
        .arg("--noincremental")
        .stderr(std::process::Stdio::null());
    crate::paths::output_bounded_for(&mut rebuild, std::time::Duration::from_secs(5))
        .filter(|(status, _)| status.success())
        .context("Could not refresh Plasma's installed applications")?;
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if register().is_ok() {
            return Ok(());
        }
    }
    register()
}

fn assign_shortcut(app: &str, keys: &[KeySequence]) -> Result<()> {
    let mut args = action(app);
    args.push(keys.len().to_string());
    args.extend(keys.iter().flat_map(key_args));
    // Use NoAutoloading to assign the exact keys and SetPresent to activate
    // Kolira's desktop actions on their first registration in this session.
    let activates = matches!(app, HOTKEY_APP | WALLPAPER_HOTKEY_APP) && !keys.is_empty();
    args.push(if activates { "6" } else { "4" }.into());
    let assigned: Vec<(KeySequence,)> =
        serde_json::from_value(accelerator("setShortcutKeys", "asa(ai)u", &args)?)?;
    let assigned: std::collections::BTreeSet<_> = assigned.into_iter().map(|(key,)| key).collect();
    if !assigned
        .iter()
        .eq(keys.iter().collect::<std::collections::BTreeSet<_>>())
    {
        bail!("Plasma did not register the requested shortcut for {app}");
    }
    if activates && !shortcut_is_active(app)? {
        bail!("Plasma saved the shortcut but did not activate it for {app}");
    }
    Ok(())
}

fn shortcut_is_active(app: &str) -> Result<bool> {
    let component = accelerator("getComponent", "s", &[app.into()])?;
    let path = component
        .as_str()
        .context("Invalid Plasma shortcut component")?;
    accelerator_call(path, "org.kde.kglobalaccel.Component", "isActive", "", &[])?
        .as_bool()
        .context("Invalid Plasma shortcut activation response")
}

fn ensure_shortcut_active(app: &str, keys: &[KeySequence]) -> Result<()> {
    if !keys.is_empty() && !shortcut_is_active(app)? {
        assign_shortcut(app, keys)?;
    }
    Ok(())
}

/// Apply and verify the live binding before publishing the new preferences.
pub fn configure_shortcut(key: &str, code: i32, enabled: bool) -> Result<Value> {
    if !valid_hotkey(key) || (enabled && (launch_key(key) == "none") != (code == 0)) || code < 0 {
        bail!("Invalid shortcut {key:?}");
    }
    let key = if launch_key(key) == "none" {
        ""
    } else {
        key.trim()
    };
    let update = Map::from_iter([
        ("enabled".to_string(), json!(enabled)),
        ("hotkey".to_string(), json!(key)),
    ]);
    let _lock = crate::gui_api::lock_file(&crate::paths::theme_root().join("preferences.lock"))?;
    configure_shortcut_locked(key, code, enabled, &update, false)
}

/// First install in a Plasma session. Preserve explicit settings and any
/// existing custom assignment made in KDE System Settings.
pub fn install_shortcut() -> Result<Value> {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none()
        || std::env::var("KTM_THEME_NO_APPLY").as_deref() == Ok("1")
    {
        return Ok(stored());
    }
    let _lock = crate::gui_api::lock_file(&crate::paths::theme_root().join("preferences.lock"))?;
    let current = read_settings();
    let shortcut = current.get("quick_switch").unwrap_or(&Value::Null);
    if shortcut
        .get("enabled")
        .is_some_and(|value| value.as_bool() != Some(true))
        || shortcut
            .get("hotkey")
            .is_some_and(|value| value.as_str() != Some(DEFAULT_HOTKEY))
    {
        return Ok(stored());
    }
    let update = Map::from_iter([
        ("enabled".to_string(), json!(true)),
        ("hotkey".to_string(), json!(DEFAULT_HOTKEY)),
    ]);
    configure_shortcut_locked(DEFAULT_HOTKEY, META_K[0], true, &update, true)
}

fn configure_shortcut_locked(
    key: &str,
    code: i32,
    enabled: bool,
    update: &Map<String, Value>,
    preserve_custom: bool,
) -> Result<Value> {
    if std::env::var("KTM_THEME_NO_APPLY").as_deref() == Ok("1") {
        return store(update);
    }

    let old = shortcut_keys(HOTKEY_APP)?;
    let wanted: Vec<_> = (enabled && code != 0)
        .then_some([code, 0, 0, 0])
        .into_iter()
        .collect();
    if preserve_custom && !old.is_empty() && old != wanted {
        ensure_shortcut_active(HOTKEY_APP, &old)?;
        return Ok(stored());
    }
    if old == wanted {
        ensure_shortcut_active(HOTKEY_APP, &old)?;
        return store(update);
    }

    let mut move_voxtype = false;
    if let Some(sequence) = wanted.first() {
        if !shortcut_available(HOTKEY_APP, sequence)? {
            move_voxtype = *sequence == META_K
                && shortcut_keys(VOXTYPE_APP)? == [META_K]
                && shortcut_available(VOXTYPE_APP, &META_SHIFT_K)?;
            if !move_voxtype {
                bail!("Shortcut {key} is already in use");
            }
        }
        if !crate::paths::data_home()
            .join("applications")
            .join(HOTKEY_APP)
            .is_file()
        {
            bail!("Install Kolira to register the Quick Switch shortcut");
        }
    }
    back_up_shortcut_file()?;
    register_shortcut_action(HOTKEY_APP)?;
    let result = (|| {
        if move_voxtype {
            assign_shortcut(VOXTYPE_APP, &[META_SHIFT_K])?;
        }
        assign_shortcut(HOTKEY_APP, &wanted)?;
        store(update)
    })();
    if let Err(error) = result {
        let old_quick_switch = assign_shortcut(HOTKEY_APP, &old);
        let old_voxtype = if move_voxtype {
            assign_shortcut(VOXTYPE_APP, &[META_K])
        } else {
            Ok(())
        };
        if let Err(rollback) = old_quick_switch.and(old_voxtype) {
            bail!("{error}; restoring the previous shortcut failed: {rollback}");
        }
        return Err(error);
    }
    result
}

pub fn configure_wallpaper_shortcut(key: &str, code: i32) -> Result<Value> {
    if !valid_hotkey(key) || (launch_key(key) == "none") != (code == 0) || code < 0 {
        bail!("Invalid shortcut {key:?}");
    }
    let key = if code == 0 { "" } else { key.trim() };
    let _lock = crate::gui_api::lock_file(&crate::paths::theme_root().join("preferences.lock"))?;
    configure_wallpaper_locked(key, code, false)
}

pub fn install_wallpaper_shortcut() -> Result<Value> {
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() || crate::field::no_apply() {
        return Ok(stored());
    }
    let _lock = crate::gui_api::lock_file(&crate::paths::theme_root().join("preferences.lock"))?;
    if read_settings()
        .get("quick_switch")
        .and_then(|settings| settings.get("wallpaper_hotkey"))
        .is_some()
    {
        ensure_shortcut_active(WALLPAPER_HOTKEY_APP, &shortcut_keys(WALLPAPER_HOTKEY_APP)?)?;
        return Ok(stored());
    }
    configure_wallpaper_locked(WALLPAPER_DEFAULT_HOTKEY, META_SHIFT_K[0], true)
}

fn configure_wallpaper_locked(key: &str, code: i32, automatic: bool) -> Result<Value> {
    let update = Map::from_iter([
        ("wallpaper_hotkey".into(), json!(key)),
        ("wallpaper_shortcut_conflict".into(), json!(false)),
    ]);
    if crate::field::no_apply() {
        return store(&update);
    }
    let old = shortcut_keys(WALLPAPER_HOTKEY_APP)?;
    let wanted: Vec<_> = (code != 0).then_some([code, 0, 0, 0]).into_iter().collect();
    if automatic && !old.is_empty() && old != wanted {
        ensure_shortcut_active(WALLPAPER_HOTKEY_APP, &old)?;
        return Ok(stored());
    }
    if old == wanted {
        ensure_shortcut_active(WALLPAPER_HOTKEY_APP, &old)?;
        return store(&update);
    }
    if let Some(sequence) = wanted.first() {
        if !shortcut_available(WALLPAPER_HOTKEY_APP, sequence)? {
            if automatic {
                return store(&Map::from_iter([(
                    "wallpaper_shortcut_conflict".into(),
                    json!(true),
                )]));
            }
            bail!("Shortcut {key} is already in use");
        }
    }
    if !crate::paths::data_home()
        .join("applications")
        .join(WALLPAPER_HOTKEY_APP)
        .is_file()
    {
        bail!("Install Kolira to register the Wallpaper Quick Switch shortcut");
    }
    back_up_shortcut_file()?;
    register_shortcut_action(WALLPAPER_HOTKEY_APP)?;
    let result = assign_shortcut(WALLPAPER_HOTKEY_APP, &wanted).and_then(|()| store(&update));
    if let Err(error) = result {
        if let Err(restore) = assign_shortcut(WALLPAPER_HOTKEY_APP, &old) {
            bail!("{error}; restoring the previous shortcut failed: {restore}");
        }
        return Err(error);
    }
    result
}

/// Point KDE's global shortcut at `key` (empty/`none` unbinds).
pub fn set_hotkey(key: &str) -> Result<Value> {
    if !valid_hotkey(key) {
        bail!("Invalid shortcut {key:?}");
    }
    let _lock = crate::gui_api::lock_file(&crate::paths::theme_root().join("preferences.lock"))?;
    back_up_shortcut_file()?;
    write_shortcut(HOTKEY_APP, &launch_key(key))?;
    // `Meta+K` used to belong to voxtype-toggle; move it aside once, only
    // when it really holds that key.
    if key.trim().eq_ignore_ascii_case(DEFAULT_HOTKEY)
        && current_shortcut(VOXTYPE_APP) == DEFAULT_HOTKEY
    {
        write_shortcut(VOXTYPE_APP, VOXTYPE_FALLBACK_HOTKEY)?;
    }
    Ok(json!({"hotkey": key.trim().to_string(), "shortcutFile": shortcut_file()}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys_parse() {
        for key in [
            "Meta+K",
            "Ctrl+Shift+T",
            "Alt+F4",
            "Ctrl++",
            "Ctrl+Num+9",
            "none",
            "",
        ] {
            assert!(valid_hotkey(key), "{key:?} must be valid");
        }
        for key in ["Meta+", "Meta+K+", "+K", "Meta+Hyper+K"] {
            assert!(!valid_hotkey(key), "{key:?} must be rejected");
        }
        // A bare key is a legal KDE shortcut (`Print`, `Volume Up`).
        assert!(valid_hotkey("K"));
        assert!(valid_hotkey("Meta+K"));
    }

    #[test]
    fn shapes_and_speeds_are_checked() {
        assert!(SHAPES.contains(&"parallelogram"));
        assert!(check_card_shape("hexagon").is_err());
        assert!(check_speed("slow").is_err());
        assert!(check_reduced_motion("off").is_ok());
    }
}
