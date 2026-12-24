//! Smaller apps ricers theme: oh-my-posh (prompt), ghostty, cava, fish
//! colours, yazi, bat. The same rules as everywhere (appearance.rs): only the
//! look travels, the user's config keeps everything else.
//!
//! * **oh-my-posh** — the prompt theme file the shell's `oh-my-posh init …
//!   --config <file>` line points to travels as
//!   `~/.config/oh-my-posh/kolira.omp.json`; applying only swaps the
//!   `--config` path in existing init lines (fish/zsh/bash), never adds one;
//! * **ghostty** — like kitty: the look in `ghostty/kolira`, the user's
//!   `config` gains `config-file = ?kolira` (last);
//! * **cava** — `[color]`; the palette sets a gradient; SIGUSR1 reloads.
//! * **GTK 4 / libadwaita** — libadwaita apps ignore `gtk-theme-name`; their
//!   colours come from `~/.config/gtk-4.0/gtk.css`. The palette writes
//!   `gtk-4.0/kolira.css` (libadwaita named colours, optionally
//!   translucent so the compositor's blur shows through) and `gtk.css` gains
//!   `@import 'kolira.css';` (last, after KDE's `colors.css`).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::field::set_ini_text;
use crate::palette::{ansi16, kde_roles, Palette};
use crate::paths::{config_home, home_dir};

// ─────────────────────────────────────────────────────────────────────────────
// oh-my-posh
// ─────────────────────────────────────────────────────────────────────────────

pub const OMP_THEME: &str = ".config/oh-my-posh/kolira.omp.json";
pub const SHELL_HOSTS: &[&str] = &[".config/fish/config.fish", ".zshrc", ".bashrc"];

/// Byte span of the `--config` value in an `oh-my-posh init` line.
fn omp_config_span(line: &str) -> Option<(usize, usize)> {
    let t = line.trim_start();
    if !(t.starts_with("oh-my-posh init ")
        || t.starts_with("eval (oh-my-posh init ")
        || t.starts_with("eval \"$(oh-my-posh init "))
    {
        return None;
    }
    if !line.contains("oh-my-posh")
        || !line.contains(" init ")
        || line.trim_start().starts_with('#')
    {
        return None;
    }
    let at = line.find("--config")?;
    let mut start = at + "--config".len();
    let bytes = line.as_bytes();
    if bytes.get(start) == Some(&b'=') {
        start += 1;
    }
    while bytes.get(start) == Some(&b' ') {
        start += 1;
    }
    let end = match bytes.get(start) {
        Some(q @ (b'\'' | b'"')) => line[start + 1..]
            .find(*q as char)
            .map(|e| start + 1 + e + 1)?,
        Some(_) => line[start..]
            .find([' ', '|', ')'])
            .map(|e| start + e)
            .unwrap_or(line.len()),
        None => return None,
    };
    Some((start, end))
}

/// The prompt theme the live shell config uses (first init line found).
pub fn omp_current() -> Option<PathBuf> {
    let home = home_dir();
    for rel in SHELL_HOSTS {
        let Ok(text) = fs::read_to_string(crate::paths::live_path(rel)) else {
            continue;
        };
        for line in text.lines() {
            if let Some((s, e)) = omp_config_span(line) {
                let raw = line[s..e].trim_matches(['\'', '"']);
                let expanded = raw
                    .replace("$HOME", &home.to_string_lossy())
                    .replace("${HOME}", &home.to_string_lossy())
                    .replace("${XDG_CONFIG_HOME}", &config_home().to_string_lossy())
                    .replace("$XDG_CONFIG_HOME", &config_home().to_string_lossy());
                let path = match expanded.strip_prefix("~/") {
                    Some(rest) => home.join(rest),
                    None => PathBuf::from(expanded),
                };
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    None
}

/// Shell config files that have an oh-my-posh init line.
pub fn omp_hosts() -> Vec<String> {
    SHELL_HOSTS
        .iter()
        .filter(|rel| {
            fs::read_to_string(crate::paths::live_path(rel))
                .is_ok_and(|t| t.lines().any(|l| omp_config_span(l).is_some()))
        })
        .map(|r| r.to_string())
        .collect()
}

/// The shell config with every oh-my-posh init line pointing at the theme file.
pub fn omp_host(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        match omp_config_span(line) {
            Some((s, e)) => {
                let path = crate::paths::live_path(OMP_THEME);
                let mut escaped = String::new();
                for c in path.to_string_lossy().chars() {
                    if matches!(c, '\\' | '"' | '$') || u32::from(c) == 96 {
                        escaped.push('\\');
                    }
                    escaped.push(c);
                }
                out.push(format!("{}\"{}\"{}", &line[..s], escaped, &line[e..]));
            }
            None => out.push(line.to_string()),
        }
    }
    let mut t = out.join("\n");
    if text.ends_with('\n') {
        t.push('\n');
    }
    t
}

pub fn omp_config_paths() -> Vec<String> {
    let mut out = omp_hosts();
    if !out.is_empty() || home_dir().join(OMP_THEME).exists() {
        out.push(OMP_THEME.to_string());
    }
    out
}

// ─────────────────────────────────────────────────────────────────────────────
// ghostty
// ─────────────────────────────────────────────────────────────────────────────

pub const GHOSTTY_HOST: &str = ".config/ghostty/config";
pub const GHOSTTY_THEME: &str = ".config/ghostty/kolira";
pub const GHOSTTY_INCLUDE: &str = "config-file = ?kolira";
const GHOSTTY_LOOK: &[&str] = &[
    "theme",
    "background",
    "foreground",
    "palette",
    "cursor-color",
    "cursor-text",
    "cursor-style",
    "selection-background",
    "selection-foreground",
    "background-opacity",
    "background-blur",
    "background-image",
    "font-family",
    "font-family-bold",
    "font-family-italic",
    "font-family-bold-italic",
    "font-feature",
    "window-padding-x",
    "window-padding-y",
    "window-theme",
    "window-decoration",
    "unfocused-split-opacity",
    "minimum-contrast",
];

fn ghostty_key(line: &str) -> Option<&str> {
    let t = line.trim_start();
    if t.starts_with('#') {
        return None;
    }
    Some(t.split_once('=')?.0.trim())
}

/// (look lines, the rest without the include line).
pub fn ghostty_split(host: &str) -> (String, String) {
    let mut look = Vec::new();
    let mut rest = Vec::new();
    for line in host.lines() {
        if line.trim() == GHOSTTY_INCLUDE {
            continue;
        }
        if ghostty_key(line).is_some_and(|k| GHOSTTY_LOOK.contains(&k)) {
            look.push(line);
        } else {
            rest.push(line);
        }
    }
    let join = |v: Vec<&str>| {
        let s = v.join("\n");
        let s = s.trim_end();
        if s.is_empty() {
            String::new()
        } else {
            format!("{s}\n")
        }
    };
    (join(look), join(rest))
}

/// The user's ghostty config without its look, including the theme file last.
pub fn ghostty_host(host: &str) -> String {
    let (_, rest) = ghostty_split(host);
    let rest = rest.trim_end();
    if rest.is_empty() {
        format!("{GHOSTTY_INCLUDE}\n")
    } else {
        format!("{rest}\n\n{GHOSTTY_INCLUDE}\n")
    }
}

const GHOSTTY_BEGIN: &str = "# BEGIN kolira palette (generated)";
const GHOSTTY_END: &str = "# END kolira palette";

pub fn ghostty_colors(p: &Palette) -> String {
    let r = kde_roles(p);
    let mut out = format!("{GHOSTTY_BEGIN}\n");
    let _ = writeln!(
        out,
        "background = {}\nforeground = {}",
        r.window.hex(),
        r.text.hex()
    );
    let _ = writeln!(
        out,
        "cursor-color = {}\nselection-background = {}\nselection-foreground = {}",
        r.text.hex(),
        r.accent.hex(),
        r.selection_text.hex()
    );
    for (i, c) in ansi16(p).iter().enumerate() {
        let _ = writeln!(out, "palette = {i}={}", c.hex());
    }
    out.push_str(GHOSTTY_END);
    out.push('\n');
    out
}

fn replace_block(existing: &str, block: &str, begin: &str, end: &str) -> String {
    let mut kept = Vec::new();
    let mut inside = false;
    for line in existing.lines() {
        if line.starts_with(begin) {
            inside = true;
            continue;
        }
        if inside {
            if line.starts_with(end) {
                inside = false;
            }
            continue;
        }
        kept.push(line);
    }
    let body = kept.join("\n");
    let body = body.trim_end();
    if body.is_empty() {
        block.to_string()
    } else {
        format!("{body}\n\n{block}")
    }
}

pub fn ghostty_palette_text(current: &str, p: &Palette) -> String {
    replace_block(current, &ghostty_colors(p), GHOSTTY_BEGIN, GHOSTTY_END)
}

pub fn ghostty_apply_palette(p: &Palette) -> Result<Option<PathBuf>> {
    let host = crate::paths::live_path(GHOSTTY_HOST);
    if !host.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(&host)?;
    let theme = crate::paths::live_path(GHOSTTY_THEME);
    let mut current = fs::read_to_string(&theme).unwrap_or_default();
    if current.is_empty() {
        current = ghostty_split(&text).0; // one-time move of the look
    }
    fs::write(
        &theme,
        replace_block(&current, &ghostty_colors(p), GHOSTTY_BEGIN, GHOSTTY_END),
    )?;
    fs::write(&host, ghostty_host(&text))?;
    Ok(Some(theme))
}

// ─────────────────────────────────────────────────────────────────────────────
// cava
// ─────────────────────────────────────────────────────────────────────────────

pub const CAVA: &str = ".config/cava/config";

/// Palette target `cava`: a bottom-to-top gradient through the palette.
pub fn cava_apply_palette(p: &Palette) -> Result<Option<PathBuf>> {
    let path = config_home().join("cava/config");
    if !path.is_file() {
        return Ok(None);
    }
    let text = cava_palette_text(&fs::read_to_string(&path)?, p);
    fs::write(&path, text)?;
    reload_cava();
    Ok(Some(path))
}

pub(crate) fn cava_palette_text(existing: &str, p: &Palette) -> String {
    let r = kde_roles(p);
    let a = ansi16(p);
    let stops = [a[4], r.accent, a[5], a[1]];
    let mut text = existing.to_string();
    text = set_ini_text(&text, "color", "gradient", "1");
    text = set_ini_text(&text, "color", "gradient_count", &stops.len().to_string());
    for (i, c) in stops.iter().enumerate() {
        text = set_ini_text(
            &text,
            "color",
            &format!("gradient_color_{}", i + 1),
            &format!("'{}'", c.hex()),
        );
    }
    text = set_ini_text(
        &text,
        "color",
        "foreground",
        &format!("'{}'", r.accent.hex()),
    );
    text
}

pub const GTK4_HOST: &str = ".config/gtk-4.0/gtk.css";
pub const GTK4_CSS: &str = ".config/gtk-4.0/kolira.css";
pub const GTK3_CSS: &str = ".config/gtk-3.0/kolira.css";
const GTK_IMPORT: &str = "@import 'kolira.css';";

fn css_color(c: crate::palette::Rgb, alpha: f64) -> String {
    if alpha >= 1.0 {
        c.hex()
    } else {
        format!("alpha({}, {:.2})", c.hex(), alpha)
    }
}

/// libadwaita colours for palette `p`; `opacity` (0.3–1.0) is the alpha of
/// window/view/header/sidebar backgrounds — popovers and dialogs stay more
/// opaque so text on them reads.
pub fn gtk4_css(p: &Palette, opacity: f64) -> String {
    let o = opacity.clamp(0.3, 1.0);
    let r = kde_roles(p);
    let solid = |x: f64| (o + (1.0 - o) * x).min(1.0);
    // Views and cards a little clearer than the window — only when translucent.
    let less = |d: f64| if o >= 1.0 { 1.0 } else { (o - d).max(0.3) };
    let rows: [(&str, String); 24] = [
        ("window_bg_color", css_color(r.window, o)),
        ("window_fg_color", r.text.hex()),
        ("view_bg_color", css_color(r.view, less(0.1))),
        ("view_fg_color", r.text.hex()),
        ("headerbar_bg_color", css_color(r.header, solid(0.2))),
        ("headerbar_fg_color", r.text.hex()),
        ("headerbar_backdrop_color", css_color(r.window, o)),
        ("sidebar_bg_color", css_color(r.window_alt, o)),
        ("sidebar_fg_color", r.text.hex()),
        ("sidebar_backdrop_color", css_color(r.window, o)),
        ("secondary_sidebar_bg_color", css_color(r.window_alt, o)),
        ("card_bg_color", css_color(r.button, less(0.2))),
        ("card_fg_color", r.text.hex()),
        ("popover_bg_color", css_color(r.window_alt, solid(0.6))),
        ("popover_fg_color", r.text.hex()),
        ("dialog_bg_color", css_color(r.window_alt, solid(0.5))),
        ("dialog_fg_color", r.text.hex()),
        ("accent_bg_color", r.accent.hex()),
        ("accent_fg_color", r.selection_text.hex()),
        ("accent_color", r.accent.hex()),
        ("destructive_bg_color", r.negative.hex()),
        ("success_color", r.positive.hex()),
        ("warning_color", r.neutral.hex()),
        ("error_color", r.negative.hex()),
    ];
    let mut out = format!(
        "/* {} — generated by kolira (libadwaita colours) */\n",
        p.name
    );
    for (name, value) in rows {
        let _ = writeln!(out, "@define-color {name} {value};");
    }
    out
}

/// GTK 3 themes paint backgrounds with literal colours (no shared variable to
/// override), so translucency needs rules that win over the theme's:
/// `.background` (windows) and `.view` (lists, text areas). Opaque (1.0)
/// writes no rules — the GTK theme keeps its own look.
pub fn gtk3_css(p: &Palette, opacity: f64) -> String {
    let o = opacity.clamp(0.3, 1.0);
    let mut out = format!(
        "/* {} — generated by kolira (GTK 3 translucency) */\n",
        p.name
    );
    if o >= 1.0 {
        return out;
    }
    let r = kde_roles(p);
    let view = (o - 0.1).max(0.3);
    let _ = writeln!(
        out,
        ".background, .background:backdrop {{ background-color: {}; }}",
        css_color(r.window, o)
    );
    let _ = writeln!(
        out,
        ".view, .view:backdrop, iconview, treeview.view, textview text, scrolledwindow viewport.frame {{ background-color: {}; }}",
        css_color(r.view, view)
    );
    out
}

/// Write the GTK 4 (libadwaita) and GTK 3 colour files and import each from
/// its `gtk.css`. Returns the GTK 4 file.
pub fn gtk_apply_palette(p: &Palette, opacity: f64) -> Result<PathBuf> {
    let mut changes = Vec::new();
    for (rel, css) in [
        (GTK4_CSS, gtk4_css(p, opacity)),
        (GTK3_CSS, gtk3_css(p, opacity)),
    ] {
        let path = crate::paths::live_path(rel);
        let host = path.with_file_name("gtk.css");
        let text = crate::paths::read_optional_text(&host)?.unwrap_or_default();
        let updated = gtk_import(&text, true);
        changes.push((path, css));
        if updated != text {
            changes.push((host, updated));
        }
    }
    let destinations = changes
        .into_iter()
        .map(|(path, text)| {
            // Preserve existing symlinks, as the previous direct write did.
            let destination = if path.is_symlink() {
                path.canonicalize()
                    .with_context(|| format!("Cannot resolve {}", path.display()))?
            } else {
                path
            };
            Ok((destination, text))
        })
        .collect::<Result<Vec<_>>>()?;
    for (path, text) in destinations {
        crate::gui_api::write_bytes(&path, text.as_bytes(), None)?;
    }
    Ok(crate::paths::live_path(GTK4_CSS))
}

/// Complete GTK 4 snapshot application after ordinary file restoration.
/// An explicitly saved stylesheet already restored by the file plan wins.
pub(crate) fn plan_libadwaita_palette(
    plan: &mut crate::change_plan::Plan,
    source: &Path,
    selected: &[String],
) -> Result<()> {
    if !selected
        .iter()
        .any(|rel| Path::new(GTK4_CSS).starts_with(rel))
    {
        return Ok(());
    }
    let explicit = crate::profile::theme_file(source, GTK4_CSS).is_file();
    let palette = if !explicit && source.join("theme.json").is_file() {
        crate::theme::load(source)?.palette
    } else {
        None
    };
    let css_path = crate::paths::live_path(GTK4_CSS);
    let host_path = crate::paths::live_path(GTK4_HOST);
    let enabled = explicit || palette.is_some();
    if let Some(palette) = palette {
        plan.write_text(&css_path, gtk4_css(&palette, 1.0), "libadwaita_palette")?;
    } else if !explicit {
        plan.remove(&css_path, "libadwaita_palette_reset")?;
    }
    let host = plan.text(&host_path)?.unwrap_or_default();
    let updated = gtk_import(&host, enabled);
    if updated != host {
        plan.write_text(&host_path, updated, "libadwaita_palette")?;
    }
    Ok(())
}

/// Keep Kolira's GTK palette import unique and last in the host stylesheet.
pub fn gtk_import(text: &str, enabled: bool) -> String {
    let mut updated = crate::appearance::remove_css_imports(text, |path| path == "kolira.css");
    if enabled {
        // A merged GTK stylesheet has personal rules after the theme. CSS
        // imports belong in the preamble, before either set of rules.
        if let Some(index) = updated.find("/* BEGIN Kolira GTK rules */\n") {
            updated.insert_str(index, &format!("{GTK_IMPORT}\n"));
            return updated;
        }
        if !updated.is_empty() && !updated.ends_with('\n') {
            updated.push('\n');
        }
        updated.push_str(GTK_IMPORT);
        updated.push('\n');
    }
    updated
}

/// cava re-reads its config on SIGUSR1.
pub fn reload_cava() {
    if std::env::var("KTM_THEME_NO_APPLY").as_deref() == Ok("1") || which::which("pkill").is_err() {
        return;
    }
    let _ = crate::paths::status_bounded(
        std::process::Command::new("pkill")
            .args(["-USR1", "-x", "cava"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null()),
    );
}

// ─────────────────────────────────────────────────────────────────────────────
// fish colours, bat theme line
// ─────────────────────────────────────────────────────────────────────────────

pub const FISH_VARS: &str = ".config/fish/fish_variables";
pub const BAT_CONFIG: &str = ".config/bat/config";

/// SETUVAR records require fish's v3 format header when a file is first created.
pub fn fish_header(text: &str) -> Result<String> {
    if let Some(version) = text
        .lines()
        .find_map(|l| l.trim_start().strip_prefix("# VERSION:"))
    {
        anyhow::ensure!(
            version.trim() == "3.0",
            "Unsupported fish universal-variable format; refusing to rewrite it"
        );
        Ok(text.into())
    } else {
        Ok(format!(
            "# This file contains fish universal variable definitions.\n# VERSION: 3.0\n{text}"
        ))
    }
}

/// Universal variables that are fish's colours.
pub fn fish_colour_line(line: &str) -> bool {
    let t = line.trim_start();
    let name = t
        .strip_prefix("SETUVAR --export ")
        .or_else(|| t.strip_prefix("SETUVAR "))
        .unwrap_or("");
    name.starts_with("fish_color_")
        || name.starts_with("fish_pager_color_")
        || name.starts_with("pure_color_")
}

fn fish_var_name(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let rest = t
        .strip_prefix("SETUVAR --export ")
        .or_else(|| t.strip_prefix("SETUVAR "))?;
    Some(rest.split(':').next().unwrap_or(rest))
}

/// Lines a policy keeps / merges by an identifying name.
pub fn lines_filter(text: &str, keep: fn(&str) -> bool) -> String {
    let mut s = text
        .lines()
        .filter(|l| keep(l))
        .collect::<Vec<_>>()
        .join("\n");
    s.push('\n');
    s
}

fn name_of(line: &str) -> Option<String> {
    if let Some(n) = fish_var_name(line) {
        return Some(n.to_string());
    }
    let t = line.trim_start();
    t.strip_prefix("--")
        .map(|r| r.split(['=', ' ']).next().unwrap_or(r).to_string())
}

/// Matching lines replaced in place, new ones appended, the theme's absent
/// ones removed; everything else untouched.
pub fn lines_merge(theme: &str, live: &str, keep: fn(&str) -> bool) -> String {
    let theme_lines: Vec<&str> = theme.lines().filter(|l| keep(l)).collect();
    let mut used = vec![false; theme_lines.len()];
    let mut out: Vec<String> = Vec::new();
    for line in live.lines() {
        if !keep(line) {
            out.push(line.to_string());
            continue;
        }
        if let Some(i) = theme_lines.iter().position(|t| name_of(t) == name_of(line)) {
            if !used[i] {
                out.push(theme_lines[i].to_string());
                used[i] = true;
            }
        }
    }
    out.extend(
        theme_lines
            .iter()
            .zip(&used)
            .filter(|(_, u)| !**u)
            .map(|(l, _)| l.to_string()),
    );
    let mut text = out.join("\n");
    text.push('\n');
    text
}

pub fn bat_theme_line(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("--theme") || t.starts_with("--italic-text")
}

/// Refresh named GTK/Breeze colour definitions without adding widget selectors.
pub fn gtk_colors_with_palette(existing: &str, p: &Palette) -> String {
    let r = kde_roles(p);
    let role = |name: &str| {
        let n = name.trim_end_matches("_breeze");
        let fg = n.contains("foreground")
            || n.contains("_fg")
            || n.contains("_text")
            || n == "tooltip_text";
        if n.contains("visited") {
            r.visited
        } else if n.starts_with("link") {
            r.link
        } else if n.starts_with("error") || n.starts_with("destructive") {
            r.negative
        } else if n.starts_with("success") {
            r.positive
        } else if n.starts_with("warning") {
            r.neutral
        } else if n.contains("decoration_hover") {
            r.hover
        } else if n.contains("decoration_focus") || n.contains("decoration_color") {
            r.accent
        } else if n.contains("selected") || n.contains("accent") || n.contains("foreground_active")
        {
            if fg || n.ends_with("text") {
                r.selection_text
            } else {
                r.accent
            }
        } else if n.contains("border") {
            p.slot(2)
        } else if fg {
            r.text
        } else if n.contains("header") || n.contains("titlebar") {
            r.header
        } else if n.contains("view") || n.contains("base") {
            r.view
        } else if n.contains("button") {
            r.button
        } else if n.starts_with("tooltip")
            || n.contains("sidebar")
            || n.contains("popover")
            || n.contains("dialog")
        {
            r.window_alt
        } else if n.contains("card") {
            r.button
        } else {
            r.window
        }
    };
    let mut out = String::new();
    for line in existing.split_inclusive('\n') {
        if let Some(rest) = line.trim().strip_prefix("@define-color ") {
            if let Some(name) = rest.split_whitespace().next() {
                let colour = role(name);
                let value = rest[name.len()..].trim().trim_end_matches(';').trim();
                let formatted = value
                    .strip_prefix("alpha(")
                    .and_then(|v| v.strip_suffix(')'))
                    .and_then(|v| v.rsplit_once(','))
                    .and_then(|(_, a)| {
                        a.trim()
                            .parse::<f64>()
                            .ok()
                            .filter(|a| (0.0..=1.0).contains(a))
                    })
                    .map(|a| css_color(colour, a))
                    .unwrap_or_else(|| colour.hex());
                let _ = writeln!(out, "@define-color {name} {formatted};");
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gtk_import_preserves_other_rules_and_is_idempotent() {
        let baseline = concat!(
            "@import url('colors.css');\n",
            "/* an example:\n@import 'kolira.css';\n*/\n",
            "window { color: red; }\n",
        );
        let mixed = format!(
            "@import \"kolira.css\";\n{baseline}@import url( 'kolira.css' );\n@import url(kolira.css);"
        );
        assert_eq!(gtk_import(&mixed, false), baseline);
        let once = gtk_import(&mixed, true);
        assert_eq!(once, format!("{baseline}{GTK_IMPORT}\n"));
        assert_eq!(gtk_import(&once, true), once);
    }

    #[test]
    fn omp_swaps_only_the_config_path() {
        let fish = "oh-my-posh init fish --config '/home/u/.local/share/omp-manager/themes/aliens.omp.json' | source  # [omp-manager]\nabbr -a g git\n";
        let out = omp_host(fish);
        assert!(
            out.starts_with(&format!(
                "oh-my-posh init fish --config \"{}\" | source  # [omp-manager]",
                crate::paths::live_path(OMP_THEME).display()
            )),
            "{out}"
        );
        assert!(out.contains("abbr -a g git"));
        assert_eq!(omp_host(&out), out);
        let zsh = "eval \"$(oh-my-posh init zsh --config=~/x.json)\"\n";
        assert!(omp_host(zsh).contains(&format!(
            "--config=\"{}\")",
            crate::paths::live_path(OMP_THEME).display()
        )));
        assert_eq!(
            omp_host("# oh-my-posh init fish --config x\n"),
            "# oh-my-posh init fish --config x\n"
        );
    }

    #[test]
    fn gtk4_colours_for_libadwaita() {
        let p =
            crate::palette::parse_base16(include_str!("../data/base16/everforest.yaml"), "test")
                .unwrap();
        let opaque = gtk4_css(&p, 1.0);
        assert!(
            opaque.contains("@define-color window_bg_color #") && !opaque.contains("alpha("),
            "{opaque}"
        );
        let glass = gtk4_css(&p, 0.7);
        assert!(
            glass.contains("@define-color window_bg_color alpha(#") && glass.contains(", 0.70);"),
            "{glass}"
        );
        assert!(
            glass.contains("@define-color accent_bg_color #"),
            "accent stays solid"
        );
        assert!(gtk4_css(&p, 0.0).contains(", 0.30);"), "opacity is clamped");
        assert!(
            !gtk3_css(&p, 1.0).contains('{'),
            "opaque: the GTK 3 theme is left alone"
        );
        let g3 = gtk3_css(&p, 0.7);
        assert!(
            g3.contains(".background, .background:backdrop { background-color: alpha(#")
                && g3.contains(", 0.70); }"),
            "{g3}"
        );
        assert!(
            g3.contains(".view, .view:backdrop") && g3.contains(", 0.60); }"),
            "{g3}"
        );
    }

    #[test]
    fn ghostty_like_kitty() {
        let host = "font-size = 13\nbackground = #000000\nkeybind = ctrl+a=new_tab\nbackground-opacity = 0.8\n";
        let (look, rest) = ghostty_split(host);
        assert_eq!(look, "background = #000000\nbackground-opacity = 0.8\n");
        assert!(rest.contains("font-size = 13") && rest.contains("keybind"));
        let h = ghostty_host(host);
        assert!(h.trim_end().ends_with(GHOSTTY_INCLUDE) && !h.contains("background"));
        assert_eq!(ghostty_host(&h), h);
    }

    #[test]
    fn ghostty_apply_palette_roundtrip_in_tmp_home() {
        use std::env;
        use std::fs;

        let tmp = tempfile::tempdir().unwrap();
        env::set_var("XDG_CONFIG_HOME", tmp.path());

        let host_content = "font-size = 13\nbackground = #000000\nbackground-opacity = 0.8\nkeybind = ctrl+a=new_tab\n";
        let host_path = tmp.path().join("ghostty/config");
        fs::create_dir_all(host_path.parent().unwrap()).unwrap();
        fs::write(&host_path, host_content).unwrap();

        let p = test_palette();
        let theme_path = ghostty_apply_palette(&p).unwrap().unwrap();

        // Theme file was written with palette colors
        let theme_text = fs::read_to_string(&theme_path).unwrap();
        assert!(theme_text.contains("BEGIN kolira palette"));
        assert!(theme_text.contains("END kolira palette"));

        // Host config no longer contains look keys, has include instead
        let host_text = fs::read_to_string(&host_path).unwrap();
        assert!(!host_text.contains("background = #000000"));
        assert!(host_text.contains("config-file = ?kolira"));

        // Idempotent: applying again doesn't duplicate
        ghostty_apply_palette(&p).unwrap();
        let host_text2 = fs::read_to_string(&host_path).unwrap();
        let include_count = host_text2
            .lines()
            .filter(|l| l.trim() == GHOSTTY_INCLUDE)
            .count();
        assert_eq!(include_count, 1);

        env::remove_var("XDG_CONFIG_HOME");
    }

    fn test_palette() -> crate::palette::Palette {
        crate::palette::Palette {
            name: "test".into(),
            author: String::new(),
            variant: crate::palette::Variant::Dark,
            base: vec![
                "#000000".into(),
                "#ff0000".into(),
                "#00ff00".into(),
                "#ffff00".into(),
                "#0000ff".into(),
                "#ff00ff".into(),
                "#00ffff".into(),
                "#ffffff".into(),
                "#808080".into(),
                "#ff8080".into(),
                "#80ff80".into(),
                "#ffff80".into(),
                "#8080ff".into(),
                "#ff80ff".into(),
                "#80ffff".into(),
                "#c0c0c0".into(),
            ],
            accent: "#ff0000".into(),
            source: "test".into(),
        }
    }

    #[test]
    fn fish_and_bat_lines() {
        let live = "SETUVAR __fish_initialized:4300\nSETUVAR fish_color_command:blue\nSETUVAR fish_user_paths:/x\n";
        let theme = "SETUVAR fish_color_command:bd93f9\nSETUVAR fish_pager_color_prefix:ff79c6\n";
        let m = lines_merge(theme, live, fish_colour_line);
        assert!(
            m.contains("fish_color_command:bd93f9")
                && m.contains("fish_pager_color_prefix")
                && m.contains("fish_user_paths:/x")
        );
        assert!(!m.contains("command:blue"));
        let bat = lines_merge(
            "--theme=\"Dracula\"\n",
            "--theme=\"TwoDark\"\n--style=numbers\n",
            bat_theme_line,
        );
        assert_eq!(bat, "--theme=\"Dracula\"\n--style=numbers\n");
    }
}
