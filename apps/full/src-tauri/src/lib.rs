use futures_util::future::join_all;
use reqwest::{Client, Proxy, Url};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::Manager;

const PROBE_CACHE_TTL_SECS: u64 = 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProbeResult {
    id: String,
    label: String,
    url: String,
    status: String,
    status_code: Option<u16>,
    elapsed_ms: u128,
    checked_at: u64,
    detail: String,
    cached: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProbeCache {
    proxy_key: String,
    saved_at: u64,
    probes: Vec<ProbeResult>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NetworkCheckResponse {
    probes: Vec<ProbeResult>,
    cached: bool,
}

const SERVICES: &[(&str, &str, &str)] = &[
    ("mojang-manifest", "Minecraft · версии", "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"),
    ("mojang-assets", "Minecraft · ресурсы", "https://resources.download.minecraft.net/"),
    ("modrinth", "Modrinth · каталог", "https://api.modrinth.com/v2/"),
    ("fabric", "Fabric · загрузчик", "https://meta.fabricmc.net/v2/versions/game"),
    ("github-raw", "GitHub · контент", "https://raw.githubusercontent.com/"),
    ("jsdelivr", "jsDelivr · резервный CDN", "https://cdn.jsdelivr.net/"),
];

fn now_unix() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn settings_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("settings.json"))
}

fn cache_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("network-probes.json"))
}

fn load_settings(app: &tauri::AppHandle) -> Result<LauncherSettings, String> {
    let path = settings_path(app)?;
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("Не удалось прочитать настройки: {e}")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(LauncherSettings::default()),
        Err(error) => Err(format!("Не удалось прочитать настройки: {error}")),
    }
}

fn validate_settings(settings: &LauncherSettings) -> Result<(), String> {
    if !(1024..=65536).contains(&settings.ram_mb) {
        return Err("Объём памяти должен быть от 1024 до 65536 МБ".into());
    }
    if !["system", "none", "custom"].contains(&settings.proxy_mode.as_str()) {
        return Err("Неизвестный режим прокси".into());
    }
    if !["ru", "en"].contains(&settings.language.as_str()) {
        return Err("Неизвестный язык интерфейса".into());
    }
    if settings.proxy_mode == "custom" {
        validate_proxy_url(&settings.proxy_url)?;
    }
    Ok(())
}

fn validate_proxy_url(value: &str) -> Result<(), String> {
    let url = Url::parse(value.trim()).map_err(|_| "Укажи корректный URL прокси".to_string())?;
    if !["http", "https", "socks5"].contains(&url.scheme()) {
        return Err("Поддерживаются HTTP, HTTPS и SOCKS5-прокси".into());
    }
    if url.host_str().is_none() || url.port_or_known_default().is_none() {
        return Err("В адресе прокси должен быть указан сервер и порт".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Учётные данные в URL прокси пока не поддерживаются".into());
    }
    Ok(())
}

fn build_http_client(settings: &LauncherSettings) -> Result<Client, String> {
    validate_settings(settings)?;
    let mut builder = Client::builder()
        .user_agent(concat!("KBOKlaunch/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(8));

    match settings.proxy_mode.as_str() {
        // reqwest honours HTTP_PROXY / HTTPS_PROXY / ALL_PROXY in system mode.
        "system" => {}
        "none" => builder = builder.no_proxy(),
        "custom" => {
            validate_proxy_url(&settings.proxy_url)?;
            let proxy = Proxy::all(settings.proxy_url.trim())
                .map_err(|_| "Не удалось разобрать адрес прокси".to_string())?;
            builder = builder.proxy(proxy);
        }
        _ => return Err("Неизвестный режим прокси".into()),
    }
    builder.build().map_err(|_| "Не удалось создать сетевой клиент".into())
}

fn proxy_cache_key(settings: &LauncherSettings) -> String {
    format!("{}|{}", settings.proxy_mode, settings.proxy_url)
}

#[tauri::command]
fn get_settings(app: tauri::AppHandle) -> Result<LauncherSettings, String> {
    load_settings(&app)
}

#[tauri::command]
fn save_settings(app: tauri::AppHandle, settings: LauncherSettings) -> Result<(), String> {
    validate_settings(&settings)?;
    let path = settings_path(&app)?;
    let bytes = serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("Не удалось сохранить настройки: {e}"))?;
    if path.exists() { fs::remove_file(&path).map_err(|e| format!("Не удалось заменить настройки: {e}"))?; }
    fs::rename(tmp, path).map_err(|e| format!("Не удалось применить настройки: {e}"))
}

#[tauri::command]
async fn check_network(app: tauri::AppHandle, force: bool) -> Result<NetworkCheckResponse, String> {
    let settings = load_settings(&app)?;
    let key = proxy_cache_key(&settings);
    let path = cache_path(&app)?;
    if !force {
        if let Ok(bytes) = fs::read(&path) {
            if let Ok(cache) = serde_json::from_slice::<ProbeCache>(&bytes) {
                if cache.proxy_key == key && now_unix().saturating_sub(cache.saved_at) <= PROBE_CACHE_TTL_SECS {
                    let probes = cache.probes.into_iter().map(|mut p| { p.cached = true; p }).collect();
                    return Ok(NetworkCheckResponse { probes, cached: true });
                }
            }
        }
    }

    let client = build_http_client(&settings)?;
    let probes = join_all(SERVICES.iter().map(|(id, label, url)| {
        let client = client.clone();
        async move {
            let started = std::time::Instant::now();
            let response = client.get(*url).send().await;
            let elapsed_ms = started.elapsed().as_millis();
            let (status, status_code, detail) = match response {
                Ok(response) => ("online", Some(response.status().as_u16()), "Сервер ответил".to_string()),
                Err(error) if error.is_timeout() => ("timeout", None, "Время ожидания ответа истекло".to_string()),
                Err(error) if error.is_connect() => ("offline", None, "Нет соединения с адресом".to_string()),
                Err(_) => ("error", None, "Не удалось выполнить запрос".to_string()),
            };
            ProbeResult { id: (*id).into(), label: (*label).into(), url: (*url).into(), status: status.into(), status_code, elapsed_ms, checked_at: now_unix(), detail, cached: false }
        }
    })).await;

    let cache = ProbeCache { proxy_key: key, saved_at: now_unix(), probes: probes.clone() };
    if let Ok(bytes) = serde_json::to_vec(&cache) {
        let _ = fs::write(path, bytes);
    }
    Ok(NetworkCheckResponse { probes, cached: false })
}

#[tauri::command]
fn core_data_directory() -> String {
    kbok_core::dirs::Dirs::resolve().root.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::{build_http_client, proxy_cache_key, validate_proxy_url, LauncherSettings};
    use reqwest::{Client, Proxy};

    #[test]
    fn default_settings_use_safe_defaults() {
        let settings = LauncherSettings::default();
        assert_eq!(settings.ram_mb, 4096);
        assert_eq!(settings.proxy_mode, "system");
        assert_eq!(settings.language, "ru");
        assert!(!settings.close_on_launch);
    }

    #[test]
    fn settings_round_trip_uses_frontend_field_names_and_defaults_missing_fields() {
        let settings = LauncherSettings::default();
        let value = serde_json::to_value(&settings).expect("serialize settings");
        assert_eq!(value["ramMb"], 4096);
        assert_eq!(value["proxyMode"], "system");
        let decoded: LauncherSettings = serde_json::from_value(value).expect("deserialize settings");
        assert_eq!(decoded.ram_mb, settings.ram_mb);
        assert_eq!(decoded.proxy_mode, settings.proxy_mode);
        let old: LauncherSettings = serde_json::from_str(r#"{"ramMb":2048}"#).expect("old settings get defaults");
        assert_eq!(old.ram_mb, 2048);
        assert_eq!(old.proxy_mode, "system");
    }

    #[test]
    fn proxy_validation_accepts_supported_schemes() {
        for url in ["http://127.0.0.1:8080", "https://proxy.example:443", "socks5://127.0.0.1:1080"] {
            assert!(validate_proxy_url(url).is_ok(), "{url}");
        }
    }

    #[test]
    fn proxy_validation_rejects_invalid_urls_and_embedded_credentials() {
        for url in ["ftp://127.0.0.1:21", "socks5://", "http://localhost:bad", "http://user:secret@127.0.0.1:8080"] {
            assert!(validate_proxy_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn all_proxy_modes_build_clients() {
        let mut settings = LauncherSettings::default();
        assert!(build_http_client(&settings).is_ok());
        settings.proxy_mode = "none".into();
        assert!(build_http_client(&settings).is_ok());
        settings.proxy_mode = "custom".into();
        settings.proxy_url = "socks5://127.0.0.1:1080".into();
        assert!(build_http_client(&settings).is_ok());
        assert!(Client::builder().build().is_ok());
        assert!(Proxy::all("http://127.0.0.1:8080").is_ok());
    }

    #[test]
    fn probe_cache_key_changes_when_proxy_changes() {
        let system = LauncherSettings::default();
        let mut direct = system.clone();
        direct.proxy_mode = "none".into();
        let mut custom = system.clone();
        custom.proxy_mode = "custom".into();
        custom.proxy_url = "http://127.0.0.1:8080".into();
        let mut other_custom = custom.clone();
        other_custom.proxy_url = "http://127.0.0.1:8888".into();
        assert_ne!(proxy_cache_key(&system), proxy_cache_key(&direct));
        assert_ne!(proxy_cache_key(&system), proxy_cache_key(&custom));
        assert_ne!(proxy_cache_key(&custom), proxy_cache_key(&other_custom));
    }
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![get_settings, save_settings, check_network, core_data_directory])
        .run(tauri::generate_context!())
        .expect("ошибка запуска KBOKlaunch");
}
