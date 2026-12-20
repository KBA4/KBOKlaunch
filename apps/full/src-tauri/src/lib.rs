use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
use tauri::Manager;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LauncherSettings {
    ram_mb: u32,
    java_path: String,
    close_on_launch: bool,
    proxy_mode: String,
    proxy_url: String,
    sound: bool,
    animations: bool,
    language: String,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            ram_mb: 4096,
            java_path: String::new(),
            close_on_launch: false,
            proxy_mode: "system".into(),
            proxy_url: String::new(),
            sound: true,
            animations: true,
            language: "ru".into(),
        }
    }
}

fn settings_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("settings.json"))
}

#[tauri::command]
fn get_settings(app: tauri::AppHandle) -> Result<LauncherSettings, String> {
    let path = settings_path(&app)?;
    let Ok(bytes) = fs::read(path) else {
        return Ok(LauncherSettings::default());
    };
    serde_json::from_slice(&bytes).map_err(|e| format!("Не удалось прочитать настройки: {e}"))
}

#[tauri::command]
fn save_settings(app: tauri::AppHandle, settings: LauncherSettings) -> Result<(), String> {
    if !(1024..=65536).contains(&settings.ram_mb) {
        return Err("Объём памяти должен быть от 1024 до 65536 МБ".into());
    }
    if !["system", "none", "custom"].contains(&settings.proxy_mode.as_str()) {
        return Err("Неизвестный режим прокси".into());
    }
    if !["ru", "en"].contains(&settings.language.as_str()) {
        return Err("Неизвестный язык интерфейса".into());
    }
    let path = settings_path(&app)?;
    let bytes = serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?;
    fs::write(path, bytes).map_err(|e| format!("Не удалось сохранить настройки: {e}"))
}

#[tauri::command]
fn core_data_directory() -> String {
    kbok_core::dirs::Dirs::resolve().root.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::LauncherSettings;

    #[test]
    fn default_settings_use_safe_defaults() {
        let settings = LauncherSettings::default();
        assert_eq!(settings.ram_mb, 4096);
        assert_eq!(settings.proxy_mode, "system");
        assert_eq!(settings.language, "ru");
        assert!(!settings.close_on_launch);
    }

    #[test]
    fn settings_round_trip_uses_frontend_field_names() {
        let settings = LauncherSettings::default();
        let value = serde_json::to_value(&settings).expect("serialize settings");
        assert_eq!(value["ramMb"], 4096);
        assert_eq!(value["proxyMode"], "system");
        let decoded: LauncherSettings = serde_json::from_value(value).expect("deserialize settings");
        assert_eq!(decoded.ram_mb, settings.ram_mb);
        assert_eq!(decoded.proxy_mode, settings.proxy_mode);
    }
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_settings, save_settings, core_data_directory])
        .run(tauri::generate_context!())
        .expect("ошибка запуска KBOKlaunch");
}
