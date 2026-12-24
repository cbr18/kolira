use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    os::unix::fs::{symlink, PermissionsExt},
    path::PathBuf,
    process::{Command, Output, Stdio},
};
use tempfile::TempDir;
struct Home(TempDir);
impl Home {
    fn new() -> Self {
        let h = Self(tempfile::tempdir().unwrap());
        h.write(
            ".config/kdeglobals",
            "[General]\nColorScheme=Old\nTerminalApplication=my-terminal\n",
        );
        h.theme("next", true);
        h
    }
    fn path(&self, p: &str) -> PathBuf {
        self.0.path().join(p)
    }
    fn write(&self, p: &str, text: &str) {
        let p = self.path(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    fn theme(&self, name: &str, package: bool) {
        self.write(
            &format!(".config/kolira/themes/{name}/.config/kdeglobals"),
            "[General]\nColorScheme=New\nTerminalApplication=must-not-arrive\n",
        );
        if package {
            self.write(
                &format!(".config/kolira/themes/{name}/theme.json"),
                &json!({"schema":"kolira/theme@2","name":name}).to_string(),
            );
        }
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_kolira"));
        c.args(args)
            .env("HOME", self.0.path())
            .env("XDG_CONFIG_HOME", self.path(".config"))
            .env("XDG_DATA_HOME", self.path(".local/share"))
            .env("XDG_CACHE_HOME", self.path(".cache"))
            .env("KTM_OFFLINE", "1")
            .env("KTM_THEME_NO_APPLY", "1")
            .env_remove("WALLPAPER_DIR");
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
    fn rpc_raw(&self, method: &str, args: Value) -> Value {
        let mut child = self
            .command(&["core", method])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(args.to_string().as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)))
    }
    fn rpc(&self, method: &str, args: Value) -> Value {
        let out = self.rpc_raw(method, args);
        assert_eq!(out["ok"], true, "{method}: {out}");
        out["data"].clone()
    }
    fn preview(&self, name: &str, keep: bool) -> Value {
        self.rpc(
            "profile.preview",
            json!({"name":name,"keep_wallpaper":keep}),
        )
    }
    fn apply_reviewed(&self, report: &Value) {
        self.rpc("profile.apply",json!({"name":report["name"],"keep_wallpaper":report["keep_wallpaper"],"components":report["components"],"preview_token":report["token"],"skip_dependencies":true}));
    }
    fn assert_files(&self, report: &Value) {
        use sha2::{Digest, Sha256};
        for file in report["files"].as_array().unwrap() {
            let label = file["path"].as_str().unwrap();
            let p = if let Some(rel) = label.strip_prefix("~/") {
                self.path(rel)
            } else {
                PathBuf::from(label)
            };
            if file["operation"] == "delete" {
                assert!(!p.exists(), "{label}");
            } else if file["symlink"] != true {
                assert_eq!(
                    format!("{:x}", Sha256::digest(fs::read(&p).unwrap())),
                    file["after_sha256"].as_str().unwrap(),
                    "{label}"
                );
            }
        }
    }
}

#[test]
fn preview_is_readonly_and_confirmed_result_matches_every_file() {
    let h = Home::new();
    let before = fs::read(h.path(".config/kdeglobals")).unwrap();
    let report = h.preview("next", false);
    assert_eq!(fs::read(h.path(".config/kdeglobals")).unwrap(), before);
    assert!(!h.path(".config/kolira/backups").exists());
    assert!(!h.path(".config/kolira/operations").exists());
    assert_eq!(report["file_count"], 1);
    assert!(!report["files"][0]["diff"]
        .as_str()
        .unwrap()
        .contains("+TerminalApplication=must-not-arrive"));
    h.apply_reviewed(&report);
    h.assert_files(&report);
    assert!(fs::read_to_string(h.path(".config/kdeglobals"))
        .unwrap()
        .contains("my-terminal"));
}

#[test]
fn journal_resets_and_user_edits_match_actual_apply() {
    let h = Home::new();
    h.theme("first", true);
    h.write(
        ".config/kolira/themes/first/.config/wofi/style.css",
        "window { color: red; }\n",
    );
    let first = h.preview("first", false);
    h.apply_reviewed(&first);
    let journal = h.path(".config/kolira/apply-journal/journal.json");
    let original = fs::read(&journal).unwrap();
    let report = h.preview("next", false);
    assert_eq!(fs::read(&journal).unwrap(), original);
    assert!(report["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["operation"] == "delete" && f["path"].as_str().unwrap().contains("wofi")));
    h.apply_reviewed(&report);
    h.assert_files(&report);
    // A personal edit after the previous theme is not a previous-theme artifact.
    let first = h.preview("first", false);
    h.apply_reviewed(&first);
    h.write(".config/wofi/style.css", "my edited CSS\n");
    let report = h.preview("next", false);
    assert!(!report["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["path"].as_str().unwrap().contains("wofi/style.css")));
    h.apply_reviewed(&report);
    h.assert_files(&report);
    assert_eq!(
        fs::read_to_string(h.path(".config/wofi/style.css")).unwrap(),
        "my edited CSS\n"
    );
}

#[test]
fn stale_live_source_permissions_and_options_require_new_review() {
    for change in 0..4 {
        let h = Home::new();
        let report = h.preview("next", false);
        match change {
            0 => h.write(".config/kdeglobals", "[General]\nColorScheme=Edited\n"),
            1 => h.write(
                ".config/kolira/themes/next/.config/kdeglobals",
                "[General]\nColorScheme=ChangedTheme\n",
            ),
            2 => fs::set_permissions(
                h.path(".config/kdeglobals"),
                fs::Permissions::from_mode(0o640),
            )
            .unwrap(),
            _ => {}
        }
        let before = fs::read(h.path(".config/kdeglobals")).unwrap();
        let result=h.rpc_raw("profile.apply",json!({"name":"next","preview_token":report["token"],"keep_wallpaper":change==3,"skip_dependencies":true}));
        assert_eq!(result["ok"], false, "{result}");
        assert!(result["error"].as_str().unwrap().contains("PREVIEW_STALE"));
        assert_eq!(fs::read(h.path(".config/kdeglobals")).unwrap(), before);
        assert!(!h.path(".config/kolira/active-profile").exists());
    }
}

#[test]
fn partial_legacy_selection_and_cli_confirmation_share_the_contract() {
    let h = Home::new();
    h.theme("legacy", false);
    h.write(".config/kwinrc", "[Compositing]\nAnimationSpeed=3\n");
    h.write(
        ".config/kolira/themes/legacy/.config/kwinrc",
        "[Compositing]\nAnimationSpeed=6\n",
    );
    let out = h.run(&["preview", "legacy", "--components=kwin", "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(!report["files"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["path"].as_str().unwrap().contains("kdeglobals")));
    let token = format!("--preview-token={}", report["token"].as_str().unwrap());
    let out = h.run(&[
        "apply",
        "legacy",
        "--components=kwin",
        &token,
        "--without-dependencies",
        "--json",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    h.assert_files(&report);
}

#[test]
fn missing_assets_are_reported_and_preserved_in_the_plan() {
    let h = Home::new();
    h.write(".config/kdeglobals", "[Icons]\nTheme=breeze\n");
    h.write(
        ".config/kolira/themes/next/.config/kdeglobals",
        "[Icons]\nTheme=ThisIconThemeDoesNotExist\n",
    );
    h.write(".config/kolira/themes/next/theme.json",&json!({"schema":"kolira/theme@2","name":"next","values":{"icon_theme":"ThisIconThemeDoesNotExist"},"dependencies":[{"kind":"icons","name":"ThisIconThemeDoesNotExist","source":"aur","id":"not-installed-pkg","exact":true}]}).to_string());
    let report = h.preview("next", false);
    assert!(!report["missing"].as_array().unwrap().is_empty());
    assert!(!report["dependencies"].as_array().unwrap().is_empty());
    assert!(report["kept_fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f == "icon_theme"));
    h.apply_reviewed(&report);
    h.assert_files(&report);
    assert!(fs::read_to_string(h.path(".config/kdeglobals"))
        .unwrap()
        .contains("Theme=breeze"));
}

#[test]
fn jsonc_diff_keeps_comments_and_personal_keys() {
    let h = Home::new();
    h.write(
        ".config/zed/settings.json",
        "{\n // personal\n \"theme\":\"Old\",\n \"ui_font_size\":19,\n}\n",
    );
    h.write(
        ".config/kolira/themes/next/.config/zed/settings.json",
        "{\"theme\":\"New\",\"ui_font_size\":10}",
    );
    let report = h.preview("next", false);
    h.apply_reviewed(&report);
    h.assert_files(&report);
    let text = fs::read_to_string(h.path(".config/zed/settings.json")).unwrap();
    assert!(
        text.contains("// personal") && text.contains("\"ui_font_size\":19"),
        "{text}"
    );
}

#[test]
fn save_current_first_never_overwrites_an_existing_theme() {
    let h = Home::new();
    h.rpc("profile.save_before_apply", json!({"name":"before-next"}));
    let path = h.path(".config/kolira/themes/before-next/theme.json");
    let saved = fs::read(&path).unwrap();
    for name in ["before-next", "BEFORE-NEXT", "../escape"] {
        assert_eq!(
            h.rpc_raw("profile.save_before_apply", json!({"name":name}))["ok"],
            false
        );
    }
    assert_eq!(fs::read(path).unwrap(), saved);
    assert_eq!(
        fs::read_to_string(h.path(".config/kolira/active-profile"))
            .unwrap()
            .trim(),
        "before-next"
    );
}

#[test]
fn capture_live_publishes_package_without_editing_the_desktop() {
    let h = Home::new();
    let host = ".config/kitty/kitty.conf";
    let include = ".config/kitty/kolira.conf";
    let marker = ".config/kolira/active-profile";
    h.write(host, "include kolira.conf\nbackground #102030\n");
    h.write(include, "background #000000\n");
    h.write(marker, "next\n");
    let before = [host, include, marker, ".config/kdeglobals"]
        .map(|rel| (rel, fs::read(h.path(rel)).unwrap()));

    h.rpc(
        "profile.capture_live",
        json!({"name":"Captured","description":"snapshot",
        "include_wallpaper":false,"make_look_and_feel":true}),
    );

    let target = h.path(".config/kolira/themes/Captured");
    let package: Value =
        serde_json::from_slice(&fs::read(target.join("theme.json")).unwrap()).unwrap();
    assert_eq!(package["description"], "snapshot");
    assert_eq!(package["values"]["look_and_feel"], "kolira-captured");
    assert!(target
        .join(".local/share/plasma/look-and-feel/kolira-captured/contents/defaults")
        .is_file());
    assert!(fs::read_to_string(target.join(include))
        .unwrap()
        .trim_end()
        .ends_with("background #102030"));
    for (rel, expected) in before {
        assert_eq!(fs::read(h.path(rel)).unwrap(), expected, "{rel}");
    }
    assert!(!h
        .path(".local/share/plasma/look-and-feel/kolira-captured")
        .exists());
    for name in ["Captured", "captured", "../escape"] {
        assert_eq!(
            h.rpc_raw("profile.capture_live", json!({"name":name}))["ok"],
            false
        );
    }
}

#[test]
fn malicious_resource_symlink_is_rejected_by_preview_without_any_write() {
    let h = Home::new();
    h.write("private", "secret");
    let rel = ".local/share/color-schemes/Probe.colors";
    h.write(".config/kolira/themes/next/theme.json",&json!({"schema":"kolira/theme@2","name":"next","assets":[{"kind":"color-scheme","name":"Probe","path":rel}]}).to_string());
    let src = h.path(&format!(".config/kolira/themes/next/{rel}"));
    fs::create_dir_all(src.parent().unwrap()).unwrap();
    symlink(h.path("private"), src).unwrap();
    assert_eq!(
        h.rpc_raw("profile.preview", json!({"name":"next"}))["ok"],
        false
    );
    assert!(!h.path(rel).exists());
    assert!(!h.path(".config/kolira/backups").exists());
}

#[test]
fn all_bundled_previews_match_the_applied_files() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../..");
    let mut count = 0;
    for entry in fs::read_dir(repo.join("themes")).unwrap() {
        let source = entry.unwrap().path();
        if !source.join("theme.json").is_file() {
            continue;
        }
        let h = Home::new();
        let out = h.run(&["import", source.to_str().unwrap()]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let name = source.file_name().unwrap().to_str().unwrap();
        let report = h.preview(name, false);
        h.apply_reviewed(&report);
        h.assert_files(&report);
        count += 1;
    }
    assert_eq!(count, 9);
}

#[test]
fn keep_wallpaper_and_saved_copy_use_the_same_plan() {
    for keep in [false, true] {
        let h = Home::new();
        h.theme("legacy", false);
        let apple = ".config/plasma-org.kde.plasma.desktop-appletsrc";
        h.write(apple,"[Containments][1]\nplugin=org.kde.plasma.folder\nwallpaperplugin=org.kde.image\n\n[Containments][1][Wallpaper][org.kde.image][General]\nImage=/old.jpg\n");
        let image_url =
            format!("file://{}", h.path("restored wall.jpg").display()).replace(' ', "%20");
        h.write(&format!(".config/kolira/themes/legacy/{apple}"),&format!("[Containments][1]\nplugin=org.kde.plasma.folder\nwallpaperplugin=org.kde.image\n\n[Containments][1][Wallpaper][org.kde.image][General]\nImage={image_url}\n"));
        h.write(
            ".config/kolira/themes/legacy/wallpaper/source",
            h.path("restored wall.jpg").to_str().unwrap(),
        );
        h.write(
            ".config/kolira/themes/legacy/wallpaper/copy.jpg",
            "image bytes",
        );
        let report = h.preview("legacy", keep);
        assert!(!h.path("restored wall.jpg").exists());
        h.apply_reviewed(&report);
        h.assert_files(&report);
        assert_eq!(h.path("restored wall.jpg").exists(), !keep);
        if !keep {
            assert!(fs::read_to_string(h.path(apple))
                .unwrap()
                .contains(&image_url));
        }
        if keep {
            assert!(fs::read_to_string(h.path(apple))
                .unwrap()
                .contains("/old.jpg"));
        }
    }
}

#[test]
fn returning_to_theme_without_configs_restores_user_baseline() {
    let h = Home::new();
    h.theme("empty", true);
    let originals = [
        (".config/Code/User/settings.json", "{\n // personal comment\n \"workbench.colorTheme\": \"My theme\",\n \"editor.fontSize\": 17\n}\n"),
        (".config/gtk-3.0/settings.ini", "[Settings]\ngtk-theme-name=MyGTK\ngtk-font-name=MyFont 12\n"),
        (".config/cava/config", "[color]\ngradient=0\nforeground='#123456'\n[general]\nframerate=60\n"),
        (".config/kitty/kolira.conf", "background #112233\n"),
        (".config/kitty/kitty.conf", "font_size 14\ninclude kolira.conf\n"),
    ];
    for (rel, text) in originals {
        h.write(rel, text);
    }
    let initial = h.preview("empty", false);
    h.apply_reviewed(&initial);
    for (rel, text) in originals {
        assert_eq!(
            fs::read_to_string(h.path(rel)).unwrap(),
            text,
            "initial empty theme altered {rel}"
        );
    }
    for (rel, text) in [
        (
            ".config/Code/User/settings.json",
            "{\"workbench.colorTheme\":\"Other\"}",
        ),
        (
            ".config/gtk-3.0/settings.ini",
            "[Settings]\ngtk-theme-name=OtherGTK\ngtk-font-name=OtherFont 10\n",
        ),
        (
            ".config/cava/config",
            "[color]\ngradient=1\nforeground='#abcdef'\n",
        ),
        (".config/kitty/kolira.conf", "background #abcdef\n"),
    ] {
        h.write(&format!(".config/kolira/themes/next/{rel}"), text);
    }
    h.apply_reviewed(&h.preview("next", false));
    for _ in 0..2 {
        let back = h.preview("empty", false);
        h.apply_reviewed(&back);
        h.assert_files(&back);
        for (rel, text) in originals {
            assert_eq!(
                fs::read_to_string(h.path(rel)).unwrap(),
                text,
                "round trip altered {rel}"
            );
        }
        h.apply_reviewed(&h.preview("next", false));
    }
}

#[test]
fn partial_profiles_round_trip_across_review_and_schedule() {
    use chrono::{Datelike, Local};

    let h = Home::new();
    h.theme("first", true);
    h.write(
        ".config/kolira/themes/third/theme.json",
        r#"{"schema":"kolira/theme@2","name":"third"}"#,
    );
    let fixtures = [
        (
            ".config/kcminputrc",
            "[Mouse]\ncursorTheme=OriginalCursor\n",
            "next",
            "[Mouse]\ncursorTheme=SecondCursor\n",
        ),
        (
            ".config/kwinrc",
            "[Plugins]\nblurEnabled=false\n",
            "next",
            "[Plugins]\nblurEnabled=true\n",
        ),
        (
            ".config/gtk-3.0/settings.ini",
            "[Settings]\ngtk-theme-name=MyGTK\ngtk-font-name=MyFont 12\n",
            "next",
            "[Settings]\ngtk-theme-name=OtherGTK\n",
        ),
        (
            ".config/Code/User/settings.json",
            "{\"workbench.colorTheme\":\"Original\",\"editor.fontSize\":17}",
            "third",
            "{\"workbench.colorTheme\":\"Third\"}",
        ),
    ];
    for (rel, before, name, theme_value) in fixtures {
        h.write(rel, before);
        h.write(&format!(".config/kolira/themes/{name}/{rel}"), theme_value);
    }
    h.write(
        ".config/kolira/themes/next/.config/kdeglobals",
        "[General]\nColorScheme=Second\n[KDE]\nwidgetStyle=Fusion\n",
    );

    h.apply_reviewed(&h.preview("first", false));
    let initial = [
        ".config/kdeglobals",
        ".config/kcminputrc",
        ".config/kwinrc",
        ".config/gtk-3.0/settings.ini",
        ".config/Code/User/settings.json",
    ]
    .map(|rel| (rel, fs::read(h.path(rel)).unwrap()));

    let now = Local::now();
    h.rpc(
        "schedule.put",
        json!({"rule":{"id":"switch","theme":"next","time":now.format("%H:%M").to_string(),
            "days":[now.weekday().number_from_monday()],"enabled":true}}),
    );
    h.rpc("schedule.enable", json!({"enabled":true}));
    let tick = h.run(&["schedule", "tick"]);
    assert!(
        tick.status.success(),
        "{}",
        String::from_utf8_lossy(&tick.stderr)
    );
    let events: Value = serde_json::from_slice(&tick.stdout).unwrap();
    assert_eq!(events[0]["state"], "succeeded", "{events}");
    for (rel, expected) in [
        (".config/kdeglobals", "widgetStyle=Fusion"),
        (".config/kcminputrc", "cursorTheme=SecondCursor"),
        (".config/kwinrc", "blurEnabled=true"),
        (".config/gtk-3.0/settings.ini", "gtk-theme-name=OtherGTK"),
    ] {
        assert!(
            fs::read_to_string(h.path(rel)).unwrap().contains(expected),
            "{rel}"
        );
    }

    h.apply_reviewed(&h.preview("third", false));
    assert!(
        fs::read_to_string(h.path(".config/Code/User/settings.json"))
            .unwrap()
            .contains("\"Third\"")
    );
    h.apply_reviewed(&h.preview("first", false));
    for (rel, expected) in initial {
        assert_eq!(fs::read(h.path(rel)).unwrap(), expected, "{rel}");
    }
}

#[test]
fn returning_to_missing_config_preserves_later_personal_edits() {
    let h = Home::new();
    h.theme("empty", true);
    h.write(".config/Code/User/settings.json", "{\n // keep me\n \"workbench.colorTheme\":\"Original\",\n \"workbench.iconTheme\":\"OriginalIcons\",\n \"editor.fontSize\":12\n}\n");
    h.write(
        ".config/gtk-3.0/settings.ini",
        "[Settings]\ngtk-theme-name=OriginalGTK\ngtk-font-name=OriginalFont 12\n[Other]\nkeep=1\n",
    );
    h.write(
        ".config/kolira/themes/next/.config/Code/User/settings.json",
        "{\"workbench.colorTheme\":\"Other\",\"workbench.iconTheme\":\"OtherIcons\"}",
    );
    h.write(
        ".config/kolira/themes/next/.config/gtk-3.0/settings.ini",
        "[Settings]\ngtk-theme-name=OtherGTK\ngtk-font-name=OtherFont 10\n",
    );
    h.apply_reviewed(&h.preview("next", false));
    let path = h.path(".config/Code/User/settings.json");
    let edited = fs::read_to_string(&path)
        .unwrap()
        .replace("\"OtherIcons\"", "\"MyNewIcons\"")
        .replace("12", "19");
    fs::write(&path, edited).unwrap();
    let gtk = h.path(".config/gtk-3.0/settings.ini");
    fs::write(
        &gtk,
        kolira_core::field::set_ini_text(
            &fs::read_to_string(&gtk).unwrap(),
            "Settings",
            "gtk-font-name",
            "NewPersonalFont 18",
        ),
    )
    .unwrap();
    let back = h.preview("empty", false);
    h.apply_reviewed(&back);
    h.assert_files(&back);
    let restored = fs::read_to_string(path).unwrap();
    assert!(restored.contains("keep me"));
    let value: Value = serde_json::from_str(&restored.replace("// keep me", "")).unwrap();
    assert_eq!(value["workbench.colorTheme"], "Original");
    assert_eq!(value["workbench.iconTheme"], "MyNewIcons");
    assert_eq!(value["editor.fontSize"], 19);
    let restored = fs::read_to_string(gtk).unwrap();
    assert!(
        restored.contains("gtk-theme-name=OriginalGTK"),
        "{restored}"
    );
    assert!(restored.contains("NewPersonalFont 18"), "{restored}");
    assert!(restored.contains("keep=1"));
}

#[test]
fn missing_wallpaper_returns_to_baseline_and_explicit_keep_preserves_its_file() {
    for keep in [false, true] {
        let h = Home::new();
        h.theme("empty", true);
        let apple = kolira_core::wallpaper::APPLETSRC_REL;
        let a = h.path("Pictures/A.jpg");
        let original_b = h.path("Pictures/B.jpg");
        let b = h.path(".local/share/wallpapers/Kolira/next/default/B.jpg");
        h.write("Pictures/A.jpg", "A bytes");
        let layout = |path: &std::path::Path| {
            format!("[Containments][1]\nplugin=org.kde.plasma.folder\nwallpaperplugin=org.kde.image\n\n[Containments][1][Wallpaper][org.kde.image][General]\nImage={}\n",path.display())
        };
        h.write(apple, &layout(&a));
        h.write(
            &format!(".config/kolira/themes/next/{apple}"),
            &layout(&original_b),
        );
        h.write(".config/kolira/themes/next/wallpaper/B.jpg", "B bytes");
        h.write(
            ".config/kolira/themes/next/wallpaper/source",
            original_b.to_str().unwrap(),
        );
        h.write(
            ".config/kolira/themes/next/theme.json",
            &json!({"schema":"kolira/theme@2","name":"before-rename","wallpaper":"wallpaper/B.jpg"})
                .to_string(),
        );
        h.apply_reviewed(&h.preview("next", false));
        assert!(b.is_file());
        assert!(!original_b.exists());
        assert!(!h
            .path(".local/share/wallpapers/Kolira/before-rename")
            .exists());
        let catalog = h.rpc("wallpaper.catalog", json!({"theme": "next"}));
        assert_eq!(catalog["items"][0]["local_path"], b.to_str().unwrap());
        let back = h.preview("empty", keep);
        h.apply_reviewed(&back);
        h.assert_files(&back);
        let actual = kolira_core::wallpaper::plasma_wallpaper_from(&h.path(apple)).unwrap();
        assert_eq!(PathBuf::from(actual), if keep { b.clone() } else { a });
        if keep {
            assert_eq!(fs::read_to_string(b).unwrap(), "B bytes");
        } else {
            assert!(!b.exists());
        }
    }
}

#[test]
fn returning_theme_keeps_preexisting_empty_directory_and_user_permissions() {
    let h = Home::new();
    h.theme("empty", true);
    let folder = h.path(".config/kitty");
    fs::create_dir_all(&folder).unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o750)).unwrap();
    h.write(
        ".config/kolira/themes/next/.config/kitty/kolira.conf",
        "background #123456\n",
    );
    h.apply_reviewed(&h.preview("next", false));
    h.apply_reviewed(&h.preview("empty", false));
    assert!(folder.is_dir());
    assert_eq!(
        fs::metadata(folder).unwrap().permissions().mode() & 0o777,
        0o750
    );
    assert!(!h.path(".config/kitty/kolira.conf").exists());
}

#[test]
fn directory_alias_cannot_redirect_theme_writes_into_another_resource() {
    let h = Home::new();
    h.write(
        ".local/share/icons/Personal/index.theme",
        "original user icons\n",
    );
    symlink("Personal", h.path(".local/share/icons/Incoming")).unwrap();
    h.write(
        ".config/kolira/themes/next/.local/share/icons/Incoming/index.theme",
        "theme icon package\n",
    );
    h.write(".config/kolira/themes/next/theme.json",&json!({"schema":"kolira/theme@2","name":"next","assets":[{"kind":"icons","name":"Incoming","path":".local/share/icons/Incoming"}]}).to_string());
    let preview = h.rpc_raw("profile.preview", json!({"name":"next"}));
    assert_eq!(preview["ok"], false, "{preview}");
    let apply = h.run(&["apply", "next", "--without-dependencies"]);
    assert!(!apply.status.success());
    assert_eq!(
        fs::read_to_string(h.path(".local/share/icons/Personal/index.theme")).unwrap(),
        "original user icons\n"
    );
    assert!(h.path(".local/share/icons/Incoming").is_symlink());
    assert!(!h.path(".config/kolira/backups").exists());
}

#[test]
fn gtk4_apply_respects_selection_explicit_css_and_palette_fallback() {
    use kolira_core::extras::{GTK4_CSS, GTK4_HOST};

    let h = Home::new();
    h.theme("legacy-gtk", false);
    h.write(
        ".config/kolira/themes/legacy-gtk/.config/kitty/kolira.conf",
        "background #202020\n",
    );
    let selected = || {
        h.rpc(
            "profile.preview",
            json!({"name":"legacy-gtk","components":["kitty"]}),
        )
    };
    for live_exists in [false, true] {
        if live_exists {
            h.write(GTK4_HOST, "@import url(\"kolira.css\");\n");
            h.write(GTK4_CSS, "button { color: red; }\n");
        }
        let original = fs::read(h.path(GTK4_HOST)).ok();
        let original_css = fs::read(h.path(GTK4_CSS)).ok();
        let report = selected();
        assert!(!report["files"]
            .as_array()
            .unwrap()
            .iter()
            .any(|file| { file["path"].as_str().unwrap().contains(".config/gtk-4.0") }));
        assert!(!report["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|action| action["id"] == "nautilus"));
        h.apply_reviewed(&report);
        assert_eq!(fs::read(h.path(GTK4_HOST)).ok(), original);
        assert_eq!(fs::read(h.path(GTK4_CSS)).ok(), original_css);
    }

    let themed_css =
        "@define-color window_bg_color alpha(#123456, 0.60);\nbutton { color: blue; }\n";
    let palette = serde_json::json!({
        "name":"test","author":"test","variant":"dark","base":["#000000","#111111","#222222","#333333","#444444","#555555","#666666","#777777","#888888","#999999","#aaaaaa","#bbbbbb","#cccccc","#dddddd","#eeeeee","#ffffff"],"accent":"#abcdef"
    });
    for name in ["explicit", "generated"] {
        h.write(
            &format!(".config/kolira/themes/{name}/theme.json"),
            &json!({"schema":"kolira/theme@2","name":name,"palette":palette}).to_string(),
        );
    }
    h.write(
        &format!(".config/kolira/themes/explicit/{GTK4_CSS}"),
        themed_css,
    );
    h.write(
        &format!(".config/kolira/themes/explicit/{GTK4_HOST}"),
        "@import url(\"kolira.css\");\n",
    );
    for name in ["explicit", "generated", "next"] {
        let report = h.preview(name, false);
        h.apply_reviewed(&report);
        h.assert_files(&report);
        match name {
            "explicit" => assert_eq!(fs::read_to_string(h.path(GTK4_CSS)).unwrap(), themed_css),
            "generated" => assert!(fs::read_to_string(h.path(GTK4_CSS))
                .unwrap()
                .contains("@define-color window_bg_color")),
            _ => assert!(!h.path(GTK4_CSS).exists()),
        }
    }
}

#[test]
fn manual_points_restore_gtk4_stylesheets_and_their_absence() {
    use kolira_core::extras::{GTK4_CSS, GTK4_HOST};

    let h = Home::new();
    let empty = h.rpc("restore_point.create", json!({"name":"Before GTK CSS"}));
    let host = "button { padding: 5px; }\n@import url(\"kolira.css\");\n";
    let css = "@define-color window_bg_color alpha(#123456, 0.60);\n";
    h.write(GTK4_HOST, host);
    h.write(GTK4_CSS, css);
    let saved = h.rpc("restore_point.create", json!({"name":"Custom GTK CSS"}));
    h.write(GTK4_HOST, "button { padding: 2px; }\n");

    for (point, expected) in [(saved, Some((host, css))), (empty, None)] {
        h.rpc(
            "restore_point.restore",
            json!({"id":point["id"],"confirmed":true}),
        );
        assert_eq!(
            fs::read_to_string(h.path(GTK4_HOST)).ok().as_deref(),
            expected.map(|item| item.0)
        );
        assert_eq!(
            fs::read_to_string(h.path(GTK4_CSS)).ok().as_deref(),
            expected.map(|item| item.1)
        );
    }
}

#[test]
fn gtk4_palette_save_and_apply_share_the_xdg_config_root() {
    use kolira_core::extras::{GTK4_CSS, GTK4_HOST};

    let h = Home::new();
    let config = h.path("settings");
    let cli = |args: &[&str]| {
        let output = h
            .command(args)
            .env("XDG_CONFIG_HOME", &config)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
    };
    cli(&["palette", "import", "gallery:nord"]);
    cli(&["palette", "apply", "--targets=gtk", "--gtk-opacity=0.6"]);
    let relative_css = GTK4_CSS.strip_prefix(".config/").unwrap();
    let relative_host = GTK4_HOST.strip_prefix(".config/").unwrap();
    let css = config.join(relative_css);
    let original = fs::read(&css).unwrap();
    assert!(String::from_utf8_lossy(&original).contains(", 0.60);"));
    assert!(!h.path(GTK4_CSS).exists());
    assert!(!h.path(GTK4_HOST).exists());

    cli(&["save", "translucent-gtk", "--no-wallpaper"]);
    fs::write(&css, "button { color: red; }\n").unwrap();
    cli(&["apply", "translucent-gtk", "--without-dependencies"]);
    assert_eq!(fs::read(css).unwrap(), original);
    assert!(config.join(relative_host).is_file());
}
