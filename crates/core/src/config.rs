use crate::dirs::Dirs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SkinEntry {
    pub name: String,
    /// имя файла внутри папки skins (для плащей — capes)
    pub file: String,
    /// тонкие руки (модель Alex)
    #[serde(default)] pub slim: bool,
}

/// Другой игрок: его ник и (необязательно) скин/плащ из библиотек. Нужен, чтобы видеть его в игре.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct PlayerEntry {
    pub name: String,
    #[serde(default)] pub skin: Option<String>,
    #[serde(default)] pub cape: Option<String>,
    /// добавлен автоматически (ник замечен в игре)
    #[serde(default)] pub auto: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MsCape {
    pub id: String,
    pub alias: String,
    pub url: String,
    #[serde(default)] pub active: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccountKind { Offline, Microsoft }

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AccountEntry {
    pub kind: AccountKind,
    pub name: String,
    pub uuid: String,
    #[serde(default)] pub refresh_token: String,
    #[serde(default)] pub mc_token: String,
    /// unix-время (сек), когда истекает токен Minecraft
    #[serde(default)] pub mc_expires: u64,
    /// client id, с которым выполнен вход (нужен для обновления токена)
    #[serde(default)] pub ms_client: String,
    /// ключ и id «устройства» Xbox (для подписанных запросов)
    #[serde(default)] pub dev_key: String,
    #[serde(default)] pub dev_id: String,
    /// файл скина из библиотеки skins/, привязанный к этому аккаунту
    #[serde(default)] pub skin: Option<String>,
    /// плащ из библиотеки capes/ (офлайн) или скачанный активный плащ Microsoft
    #[serde(default)] pub cape: Option<String>,
    /// плащи, доступные аккаунту Microsoft
    #[serde(default)] pub ms_capes: Vec<MsCape>,
}

impl AccountEntry {
    pub fn offline(name: &str) -> Self {
        Self { kind: AccountKind::Offline, name: name.into(), uuid: crate::auth::offline_uuid(name),
               refresh_token: String::new(), mc_token: String::new(), mc_expires: 0, ms_client: String::new(), dev_key: String::new(), dev_id: String::new(), skin: None, cape: None, ms_capes: vec![] }
    }
}

/// Сборка: своя папка игры (миры, моды, настройки), версия и загрузчик.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct InstanceEntry {
    /// имя папки внутри instances/
    pub id: String,
    pub name: String,
    pub mc: String,
    pub loader: String,
}

/// Безопасное и уникальное имя папки для сборки.
pub fn instance_id(name: &str, existing: &[InstanceEntry]) -> String {
    let mut base: String = name.trim().chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else if c == ' ' { '-' } else { '_' }).collect();
    base = base.trim_matches(|c| c == '-' || c == '_' || c == '.').to_string();
    if base.is_empty() { base = "build".into(); }
    let mut id = base.clone();
    let mut n = 2;
    while existing.iter().any(|i| i.id.eq_ignore_ascii_case(&id)) { id = format!("{base}-{n}"); n += 1; }
    id
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub username: String,
    pub accounts: Vec<AccountEntry>,
    pub selected_account: usize,
    pub ram_mb: u32,
    pub java_path: Option<PathBuf>,
    pub last_version: Option<String>,
    pub loader: String,
    pub instances: Vec<InstanceEntry>,
    pub selected_instance: Option<String>,
    pub skins: Vec<SkinEntry>,
    pub capes: Vec<SkinEntry>,
    pub players: Vec<PlayerEntry>,
    /// показ скинов и плащей офлайн-игроков (authlib-injector + локальный сервер)
    pub offline_skins: bool,
    pub skin_ely: bool,
    pub skin_mojang: bool,
    /// иконка ярлыка/сборки: ключ "<версия>|<загрузчик>" -> имя пресета или путь к png
    pub icons: HashMap<String, String>,
    pub close_on_launch: bool,
    /// анимация маскота в шапке
    pub mascot: bool,
    /// Свой Azure client ID (необязательно). Пусто — встроенный, как в MinecraftAuth
    pub ms_client_id: String,
}

impl Default for Config {
    fn default() -> Self {
        Self { username: "Player".into(), accounts: vec![], selected_account: 0, ram_mb: 2048, java_path: None,
               last_version: None, loader: "vanilla".into(), instances: vec![], selected_instance: None, skins: vec![], capes: vec![], players: vec![], offline_skins: true, skin_ely: true, skin_mojang: true, icons: HashMap::new(),
               close_on_launch: false, mascot: true, ms_client_id: String::new() }
    }
}

impl Config {
    pub fn load(dirs: &Dirs) -> Self {
        let mut c: Config = std::fs::read(dirs.root.join("config.json")).ok()
            .and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        if c.accounts.is_empty() { c.accounts.push(AccountEntry::offline(&c.username)); }
        if c.selected_account >= c.accounts.len() { c.selected_account = 0; }
        c
    }
    pub fn save(&self, dirs: &Dirs) {
        let _ = std::fs::create_dir_all(&dirs.root);
        if let Ok(b) = serde_json::to_vec_pretty(self) { let _ = std::fs::write(dirs.root.join("config.json"), b); }
    }
    pub fn account(&self) -> &AccountEntry { &self.accounts[self.selected_account.min(self.accounts.len() - 1)] }
    pub fn account_mut(&mut self) -> &mut AccountEntry { let i = self.selected_account.min(self.accounts.len() - 1); &mut self.accounts[i] }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(id: &str) -> InstanceEntry { InstanceEntry { id: id.into(), name: id.into(), mc: "1.21.4".into(), loader: "fabric".into() } }
    #[test]
    fn instance_ids_are_safe_and_unique() {
        assert_eq!(instance_id("Моя сборка", &[]), "Моя-сборка");
        assert_eq!(instance_id("a/b:c*", &[]), "a_b_c");
        assert_eq!(instance_id("  ", &[]), "build");
        assert_eq!(instance_id("PvP", &[e("pvp")]), "PvP-2");
        assert_eq!(instance_id("PvP", &[e("PvP"), e("PvP-2")]), "PvP-3");
        assert!(!instance_id("../../x", &[]).contains(['/', '\\']));
    }
}
