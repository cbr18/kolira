//! `theme-menu` — wofi launcher (replaces the bash script removed in 0.5.0).
//!
//! Same menu text and actions: apply / save-as / open the profiles folder /
//! restart Plasma Shell / status. Uses the library core directly instead of
//! shelling out to `kolira`.

use std::process::{Command, ExitCode, Stdio};

use kolira_core::paths::{config_home, profiles_dir};
use kolira_core::profile::{list_profiles, save_profile_cli};
use kolira_core::status::status;

fn wofi_command(prompt: &str, width: &str, height: &str) -> Command {
    let dir = config_home().join("wofi");
    let mut command = Command::new("wofi");
    // Wofi parses CSS from memory and resolves relative imports against cwd.
    if dir.is_dir() {
        command.current_dir(&dir);
    }
    command
        .args(["--dmenu", "--insensitive", "--prompt", prompt, "--width", width, "--height", height, "--style"])
        .arg(dir.join("style.css"));
    command
}

/// wofi dmenu; returns the selected line (None when the user cancelled).
fn wofi(prompt: &str, width: &str, height: &str) -> Option<String> {
    let output = wofi_command(prompt, width, height)
        .stdin(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn active_profile() -> String {
    status()
        .lines()
        .find_map(|line| line.strip_prefix("active_profile=").map(|v| v.to_string()))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn profile_menu(prompt: &str) -> Option<String> {
    let active = active_profile();
    let mut options = String::new();
    let profiles = list_profiles().unwrap_or_default();
    for profile in profiles {
        if profile.name == active {
            options.push_str(&format!("{}  [active]\n", profile.name));
        } else {
            options.push_str(&format!("{}\n", profile.name));
        }
    }
    if options.is_empty() {
        return None;
    }
    wofi_with_input(prompt, "360", "260", &options).map(|choice| {
        choice
            .split_whitespace()
            .next()
            .unwrap_or(&choice)
            .to_string()
    })
}

fn wofi_with_input(prompt: &str, width: &str, height: &str, input: &str) -> Option<String> {
    let mut child = wofi_command(prompt, width, height)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(input.as_bytes());
    }
    let output = child.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn main() -> ExitCode {
    let active = active_profile();
    let choices =
        "Apply profile\nSave as\nOpen profile folder\nRestart Plasma Shell\nStatus\nCancel\n";

    let action = match wofi_with_input(&format!("Theme: {active}"), "380", "260", choices) {
        Some(a) => a,
        None => return ExitCode::SUCCESS,
    };

    match action.as_str() {
        "Apply profile" => {
            if let Some(profile) = profile_menu("Apply profile") {
                let error = match kolira_core::quick_switch::apply(&profile) {
                    Ok(result) if result["outcome"] == "applied" => {
                        println!("Applied profile: {profile}");
                        if let Some(backup) = result["report"]["backup"].as_str() {
                            println!("Pre-apply backup: {backup}");
                        }
                        None
                    }
                    Ok(result) if result["outcome"] == "busy" => {
                        Some("Another appearance operation is running.".to_string())
                    }
                    Ok(result) => {
                        let names = ["missing", "dependencies"]
                            .into_iter()
                            .flat_map(|key| result[key].as_array().into_iter().flatten())
                            .filter_map(|item| item["name"].as_str())
                            .collect::<Vec<_>>();
                        Some(format!("Required theme resources: {}", names.join(", ")))
                    }
                    Err(error) => Some(format!("{error:#}")),
                };
                if let Some(error) = error {
                    eprintln!("{error}");
                    let _ = wofi_with_input("Apply failed", "540", "160", &error);
                    return ExitCode::FAILURE;
                }
            }
        }
        "Save as" => {
            let default = active_profile();
            if let Some(name) = wofi(
                &format!("Save as profile name (default {default})"),
                "420",
                "120",
            ) {
                let name = name.split_whitespace().next().unwrap_or(&name).to_string();
                match save_profile_cli(&name, None) {
                    Ok(()) => println!("Saved profile: {name}"),
                    Err(e) => eprintln!("{e}"),
                }
            }
        }
        "Open profile folder" => {
            let dir = profiles_dir();
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!("{e}");
                return ExitCode::from(1);
            }
            let dir_str = dir.to_string_lossy().to_string();
            if Command::new("dolphin")
                .arg(&dir_str)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .is_err()
            {
                let _ = Command::new("xdg-open")
                    .arg(&dir_str)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
            }
        }
        "Restart Plasma Shell" => {
            let _ = Command::new("systemctl")
                .args(["--user", "restart", "plasma-plasmashell.service"])
                .status();
        }
        "Status" => {
            print!("{}", status());
        }
        _ => {}
    }
    ExitCode::SUCCESS
}
