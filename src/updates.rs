use std::time::Duration;
use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_updater::{Update, UpdaterExt};

async fn latest(app: &AppHandle, window: &WebviewWindow) -> Result<Option<Update>, String> {
    if window.label() != "main" || cfg!(feature = "simulator") {
        return Err("当前构建未启用更新".into());
    }
    let handle = app.clone();
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(15))
        .on_before_exit(move || {
            crate::shutdown(&handle);
            handle.cleanup_before_exit();
        })
        .build()
        .map_err(|e| e.to_string())?;
    updater.check().await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn check_update(app: AppHandle, window: WebviewWindow) -> Result<Option<String>, String> {
    latest(&app, &window)
        .await
        .map(|update| update.map(|u| u.version))
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    window: WebviewWindow,
    version: String,
) -> Result<(), String> {
    // 用户确认后重新检查，避免安装刚被撤回或替换的版本。
    let mut update = latest(&app, &window)
        .await?
        .filter(|u| u.version == version)
        .ok_or("发布版本已变化，请重新检查更新")?;
    update.timeout = Some(Duration::from_secs(300));
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())
}

#[test]
#[ignore = "requires a signed installer and manifest in target/update"]
fn signed_update_manifest() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use minisign_verify::{PublicKey, Signature};
    use std::fs;
    let decode = |s: &str| String::from_utf8(STANDARD.decode(s).unwrap()).unwrap();
    let config: serde_json::Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let updater = &config["plugins"]["updater"];
    let key = PublicKey::decode(&decode(updater["pubkey"].as_str().unwrap())).unwrap();
    let release: tauri_plugin_updater::RemoteRelease =
        serde_json::from_slice(&fs::read("target/update/latest.json").unwrap()).unwrap();
    let target = "windows-x86_64";
    assert_eq!(release.version.to_string(), config["version"]);
    assert_eq!(release.version.to_string(), env!("CARGO_PKG_VERSION"));
    let endpoint = updater["endpoints"][0].as_str().unwrap();
    let base = endpoint
        .strip_suffix("/latest/download/latest.json")
        .unwrap();
    assert_eq!(
        release.download_url(target).unwrap().as_str(),
        format!("{base}/download/v{}/setup.exe", release.version)
    );
    let signature = Signature::decode(&decode(release.signature(target).unwrap())).unwrap();
    let installer = fs::read("target/update/setup.exe").unwrap();
    key.verify(&installer, &signature, false).unwrap();
}
