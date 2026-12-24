//! Exercise the real worker with disposable browser profiles and a fake process probe.

use serde_json::{json, Value};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

fn write_session(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let raw = br#"{"spaces":[{"name":"Personal","theme":{"type":"gradient","opacity":0.2}},{"name":"Space","theme":{"type":"gradient","opacity":0.1}}],"tabs":[7]}"#;
    let mut bytes = b"mozLz40\0".to_vec();
    bytes.extend((raw.len() as u32).to_le_bytes());
    bytes.extend(lz4::block::compress(raw, None, false).unwrap());
    fs::write(path, bytes).unwrap();
}

fn read_session(path: &Path) -> Value {
    let bytes = fs::read(path).unwrap();
    let size = i32::from_le_bytes(bytes[8..12].try_into().unwrap());
    serde_json::from_slice(&lz4::block::decompress(&bytes[12..], Some(size)).unwrap()).unwrap()
}

fn wait_until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !ready() {
        assert!(
            Instant::now() < deadline,
            "Timed out waiting for the Zen worker"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

fn wait_worker(worker: &mut Child) {
    wait_until(|| worker.try_wait().unwrap().is_some());
    assert!(worker.wait().unwrap().success());
}

#[test]
fn running_worker_uses_latest_theme_and_cannot_write_after_preserve() {
    let temporary = tempfile::tempdir().unwrap();
    let home = temporary.path();
    let config = home.join("config");
    let store = config.join("kolira");
    let bin = home.join("bin");
    fs::create_dir_all(&store).unwrap();
    fs::create_dir_all(&bin).unwrap();
    let probe = bin.join("pgrep");
    fs::write(
        &probe,
        "#!/bin/sh\n[ \"$2\" = 'zen-bin|zen' ] || exit 2\n> \"$HOME/probed\"\n[ -f \"$HOME/zen-running\" ]\n",
    )
    .unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o700)).unwrap();
    let sessions = [
        home.join(".zen/native.default/zen-sessions.jsonlz4"),
        config.join("zen/xdg.default/zen-sessions.jsonlz4"),
        home.join(".var/app/app.zen_browser.zen/.zen/flatpak.default/zen-sessions.jsonlz4"),
    ];
    for path in &sessions {
        write_session(path);
    }
    let pending = store.join("zen-gradient-pending.json");
    let queue = |operation: &str, opacity: f64| {
        let next = store.join("test-pending.json");
        fs::write(
            &next,
            json!({
                "operation": operation,
                "paths": sessions,
                "gradient": {"mode":"custom", "primary":[1,2,3], "secondary":"#AABBCCDD",
                             "opacity":opacity, "texture":"none", "texture_intensity":0.0}
            })
            .to_string(),
        )
        .unwrap();
        fs::rename(next, &pending).unwrap();
    };
    let launch = || {
        Command::new(env!("CARGO_BIN_EXE_kolira"))
            .arg("__zen-deferred-patch")
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", &config)
            .env("PATH", &bin)
            .env_remove("KTM_THEME_NO_APPLY")
            .spawn()
            .unwrap()
    };
    fs::write(home.join("zen-running"), "").unwrap();
    queue("apply-a", 0.4);
    let mut old = launch();
    wait_until(|| home.join("probed").exists());
    assert_eq!(
        read_session(&sessions[0])["spaces"][1]["theme"]["opacity"],
        0.1
    );
    queue("apply-b", 0.8);
    let mut new = launch();
    fs::remove_file(home.join("zen-running")).unwrap();
    wait_worker(&mut old);
    wait_worker(&mut new);
    assert!(!pending.exists());
    for path in &sessions {
        let session = read_session(path);
        assert_eq!(session["spaces"][1]["theme"]["opacity"], 0.8, "{path:?}");
        assert_eq!(session["spaces"][0]["theme"]["opacity"], 0.2);
        assert_eq!(session["tabs"], json!([7]));
    }

    fs::remove_file(home.join("probed")).unwrap();
    fs::write(home.join("zen-running"), "").unwrap();
    queue("apply-c", 0.6);
    let mut cancelled = launch();
    wait_until(|| home.join("probed").exists());
    // Successful Apply in preserve mode or a restore removes the queued patch.
    fs::remove_file(&pending).unwrap();
    fs::remove_file(home.join("zen-running")).unwrap();
    wait_worker(&mut cancelled);
    assert_eq!(
        read_session(&sessions[0])["spaces"][1]["theme"]["opacity"],
        0.8
    );
}
