use crate::dirs::Dirs;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SkinEntry {
    pub name: String,
    /// имя файла внутри папки skins
    pub file: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub username: String,
    pub ram_mb: u32,
    pub java_path: Option<PathBuf>,
    pub last_version: Option<String>,
    pub skins: Vec<SkinEntry>,
    pub selected_skin: Option<usize>,
}

impl Default for Config {
    fn default() -> Self {
        Self { username: "Player".into(), ram_mb: 2048, java_path: None, last_version: None, skins: vec![], selected_skin: None }
    }
}

impl Config {
    pub fn load(dirs: &Dirs) -> Self {
        std::fs::read(dirs.root.join("config.json")).ok()
            .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self, dirs: &Dirs) {
        let _ = std::fs::create_dir_all(&dirs.root);
        if let Ok(b) = serde_json::to_vec_pretty(self) { let _ = std::fs::write(dirs.root.join("config.json"), b); }
    }
}
