//! What applying a theme leaves to do outside the config files — offered,
//! never done silently (programs may be in a call, a game, a download):
//!
//! * **restart** a running program that reads its look only at start:
//!   Vesktop / Discord with Vencord (a newly enabled theme, the translucent
//!   window), Zen / Firefox (`user.js`, `userChrome.css`);
//! * **manual**: an application requires its native appearance controls.
//!
//! `for_theme` lists what applies to a theme here; `run` performs one action.
//! Each comes with a warning the GUI shows next to its checkbox.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Action {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub reason: String,
    pub warning: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub programs: Vec<&'static str>,
}

/// A program that reads its look at start: (id, title, process names, launch
/// commands, theme marker relative to the theme dir, warning).
struct App {
    id: &'static str,
    title: &'static str,
    processes: &'static [&'static str],
    launch: &'static [&'static str],
    marker: &'static str,
    warning: &'static str,
}

const APPS: &[App] = &[
    App {
        id: "vesktop",
        title: "Vesktop",
        processes: &["vesktop"],
        launch: &["vesktop"],
        marker: ".config/vesktop/themes",
        warning: "a voice call or screen share in Vesktop ends",
    },
    App {
        id: "discord",
        title: "Discord (Vencord)",
        processes: &["Discord", "discord"],
        launch: &["discord", "Discord"],
        marker: ".config/Vencord/themes",
        warning: "a voice call or screen share in Discord ends",
    },
    App {
        id: "zen",
        title: "Zen Browser",
        processes: &["zen-bin", "zen"],
        launch: &["zen-browser", "zen"],
        marker: ".zen",
        warning: "open calls and downloads in Zen stop; tabs come back if session restore is on",
    },
    App {
        id: "firefox",
        title: "Firefox",
        processes: &["firefox"],
        launch: &["firefox"],
        marker: ".mozilla/firefox",
        warning:
            "open calls and downloads in Firefox stop; tabs come back if session restore is on",
    },
    App {
        id: "nautilus",
        title: "Nautilus",
        processes: &["nautilus"],
        launch: &["nautilus"],
        marker: ".config/gtk-4.0",
        warning: "open Nautilus windows close; finish file operations before restarting",
    },
];

fn no_apply() -> bool {
    std::env::var("KTM_THEME_NO_APPLY").as_deref() == Ok("1")
}

/// Oldest running pid of any of `names` (the main process of the program).
fn running(names: &[&str]) -> Option<u32> {
    names.iter().find_map(|n| {
        let (_, out) = crate::paths::output_bounded(Command::new("pgrep").args(["-o", "-x", n]))?;
        String::from_utf8_lossy(&out).trim().parse().ok()
    })
}

/// Actions for theme directory `dir` on this machine.
pub fn for_theme(dir: &Path) -> Vec<Action> {
    for_theme_since(dir, None)
}

/// Did applying change any of the theme's files under `marker`? `before` is
/// the pre-apply backup (the live files as they were); without it, assume so.
fn changed(dir: &Path, marker: &str, before: Option<&Path>) -> bool {
    let Some(before) = before else { return true };
    let root = dir.join(marker);
    let mut stack = vec![root.clone()];
    while let Some(p) = stack.pop() {
        if p.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&p) {
                stack.extend(entries.flatten().map(|e| e.path()));
            }
        } else if let Ok(rel) = p.strip_prefix(dir) {
            if std::fs::read(&p).ok() != std::fs::read(before.join(rel)).ok() {
                return true;
            }
        }
    }
    false
}

fn had_ours(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|it| {
        it.flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("kolira"))
    })
}

/// [`for_theme`] right after an apply: restarts only for programs whose
/// files the apply changed (`before` = the pre-apply backup), including ones
/// the theme does not carry that went back to their default.
pub fn for_theme_since(dir: &Path, before: Option<&Path>) -> Vec<Action> {
    let mut out = Vec::new();
    for app in APPS {
        let theme_changed = dir.join(app.marker).exists() && changed(dir, app.marker, before);
        // The theme has none of it, and an earlier one left ours: it went back to stock.
        let reset =
            !dir.join(app.marker).exists() && before.is_some_and(|b| had_ours(&b.join(app.marker)));
        if (theme_changed || reset) && running(app.processes).is_some() {
            out.push(Action {
                id: app.id.into(),
                kind: "restart".into(),
                title: format!("Restart {}", app.title),
                reason: format!("{} reads the theme's look only when it starts", app.title),
                warning: app.warning.into(),
                programs: vec![],
            });
        }
    }
    out
}

/// Actions derived from the actual file plan (also used after a real apply).
pub(crate) fn for_changes(dir: &Path, changes: &[std::path::PathBuf]) -> Vec<Action> {
    let mut out = vec![];
    for app in APPS {
        let root = crate::paths::live_path(app.marker);
        let zen_roots = (app.id == "zen").then(crate::browser_appearance::zen_roots);
        if changes.iter().any(|path| {
            path.starts_with(&root)
                || zen_roots.is_some_and(|roots| {
                    roots
                        .iter()
                        .any(|root| path.starts_with(crate::paths::live_path(root)))
                })
        }) && running(app.processes).is_some()
        {
            out.push(Action {
                id: app.id.into(),
                kind: "restart".into(),
                title: format!("Restart {}", app.title),
                reason: format!("{} reads the theme's look only when it starts", app.title),
                warning: app.warning.into(),
                programs: vec![],
            });
        }
    }
    // Group the applications that read these settings only on startup.
    let appearance_markers = [
        (".config/micro", "Micro"),
        (crate::neovim::DATA, "Neovim"),
        (".config/glow", "Glow"),
        (".config/GIMP/3.0", "GIMP"),
        (".config/heroic", "Heroic"),
        (".local/share/PrismLauncher", "Prism Launcher"),
        (".vim", "Vim"),
        (".config/mpv", "mpv"),
        (".config/cliamp", "Cliamp"),
    ];
    let programs: Vec<_> = appearance_markers
        .into_iter()
        .filter_map(|(marker, name)| {
            let root = crate::paths::live_path(marker);
            changes
                .iter()
                .any(|path| path.starts_with(&root))
                .then_some(name)
        })
        .collect();
    if !programs.is_empty() {
        out.push(Action {
            id: "appearance_reload".into(),
            kind: "manual".into(),
            title: "It is recommended to restart these programs.".into(),
            reason: "".into(),
            warning: "".into(),
            programs,
        });
    }
    let konsole = crate::paths::data_home().join("konsole");
    if changes.iter().any(|p| p.starts_with(&konsole))
        && (running(&["konsole", "yakuake"]).is_some())
    {
        out.push(Action{id:"konsole_appearance".into(),kind:"manual".into(),title:"Konsole / Yakuake: refresh the colour scheme in the profile settings".into(),
            reason:"Existing sessions keep their own profile; choose the updated colour scheme in Appearance".into(),warning:"Terminal sessions are kept running".into(),programs:vec![]});
    }
    out.extend(
        for_theme(dir)
            .into_iter()
            .filter(|action| action.kind == "manual"),
    );
    let mut seen = std::collections::HashSet::new();
    out.retain(|action| seen.insert(action.id.clone()));
    out
}

/// Ask `pid` to quit (SIGTERM — a normal quit: browsers save the session)
/// and wait up to `timeout` for every process named `names` to end.
fn quit(pid: u32, names: &[&str], timeout: Duration) -> Result<()> {
    let _ = crate::paths::status_bounded(Command::new("kill").args(["-TERM", &pid.to_string()]));
    let start = Instant::now();
    while running(names).is_some() {
        if start.elapsed() > timeout {
            bail!(
                "it did not quit within {} s — close it yourself",
                timeout.as_secs()
            );
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(())
}

fn launch(commands: &[&str]) -> Result<String> {
    use std::os::unix::process::CommandExt;
    for cmd in commands {
        if which::which(cmd).is_err() {
            continue;
        }
        Command::new(cmd)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        return Ok((*cmd).to_string());
    }
    bail!("none of {} is installed", commands.join(", "))
}

/// Perform action `id` (from `for_theme`).
pub fn run(id: &str) -> Result<String> {
    if let Some(app) = APPS.iter().find(|a| a.id == id) {
        let Some(pid) = running(app.processes) else {
            return Ok(format!("{} is not running", app.title));
        };
        if no_apply() {
            return Ok(format!("would restart {} (KTM_THEME_NO_APPLY)", app.title));
        }
        quit(pid, app.processes, Duration::from_secs(20))?;
        let bin = launch(app.launch)?;
        return Ok(format!("{} restarted ({bin})", app.title));
    }
    bail!("unknown action {id:?}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_for_an_empty_theme() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(for_theme(tmp.path()).iter().all(|a| a.kind != "manual"));
    }

    #[test]
    fn restart_only_when_the_apply_changed_files() {
        let tmp = tempfile::tempdir().unwrap();
        let (theme, backup) = (tmp.path().join("theme"), tmp.path().join("backup"));
        for d in [&theme, &backup] {
            std::fs::create_dir_all(d.join(".config/vesktop/themes")).unwrap();
        }
        std::fs::write(theme.join(".config/vesktop/themes/t.css"), "a").unwrap();
        std::fs::write(backup.join(".config/vesktop/themes/t.css"), "a").unwrap();
        assert!(!changed(&theme, ".config/vesktop/themes", Some(&backup)));
        std::fs::write(backup.join(".config/vesktop/themes/t.css"), "b").unwrap();
        assert!(changed(&theme, ".config/vesktop/themes", Some(&backup)));
        assert!(changed(&theme, ".config/vesktop/themes", None));
    }

    #[test]
    fn manual_reload_lists_only_the_programs_whose_files_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let changes = [
            crate::paths::live_path(".config/micro/colorschemes/kolira.micro"),
            crate::paths::live_path(".config/micro/settings.json"),
            crate::paths::live_path(".config/mpv/mpv.conf"),
            crate::paths::live_path(".config/mpv-unrelated/settings"),
        ];
        let actions = for_changes(tmp.path(), &changes);
        assert_eq!(
            actions
                .iter()
                .find(|action| action.id == "appearance_reload")
                .unwrap()
                .programs,
            ["Micro", "mpv"]
        );
        assert!(for_changes(tmp.path(), &changes[3..])
            .iter()
            .all(|action| action.id != "appearance_reload"));
    }

    #[test]
    fn unknown_action_is_an_error() {
        assert!(run("rm -rf").is_err());
    }
}
