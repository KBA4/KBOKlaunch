//! Установка Fabric, Quilt, Forge и NeoForge поверх ванильной версии.
use crate::{dirs::Dirs, download::{download_bytes, Progress}, version::read_json, Error, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Loader { Vanilla, Fabric, Quilt, Forge, NeoForge }

impl Loader {
    pub const ALL: [Loader; 5] = [Loader::Vanilla, Loader::Fabric, Loader::Quilt, Loader::Forge, Loader::NeoForge];
    pub fn label(self) -> &'static str {
        match self { Loader::Vanilla => "Vanilla", Loader::Fabric => "Fabric", Loader::Quilt => "Quilt", Loader::Forge => "Forge", Loader::NeoForge => "NeoForge" }
    }
    pub fn key(self) -> &'static str {
        match self { Loader::Vanilla => "vanilla", Loader::Fabric => "fabric", Loader::Quilt => "quilt", Loader::Forge => "forge", Loader::NeoForge => "neoforge" }
    }
    pub fn from_key(s: &str) -> Loader { Loader::ALL.into_iter().find(|l| l.key() == s).unwrap_or(Loader::Vanilla) }
}

/// Определяет загрузчик по id профиля.
pub fn id_loader(id: &str) -> Option<Loader> {
    let l = id.to_lowercase();
    if l.starts_with("fabric-loader-") { Some(Loader::Fabric) }
    else if l.starts_with("quilt-loader-") { Some(Loader::Quilt) }
    else if l.contains("neoforge") { Some(Loader::NeoForge) }
    else if l.contains("forge") { Some(Loader::Forge) }
    else { None }
}

#[derive(Clone, Debug)]
pub struct Profile { pub id: String, pub mc: String, pub loader: Loader }

/// Все установленные профили загрузчиков (версии с inheritsFrom).
pub fn list_profiles(dirs: &Dirs) -> Vec<Profile> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(dirs.versions()) else { return out };
    for e in rd.flatten() {
        let id = e.file_name().to_string_lossy().into_owned();
        if let (Ok(j), Some(l)) = (read_json(dirs, &id), id_loader(&id)) {
            if let Some(mc) = j.inherits_from { out.push(Profile { id, mc, loader: l }); }
        }
    }
    out.sort_by(|a, b| b.id.cmp(&a.id));
    out
}

pub fn find_profile(dirs: &Dirs, mc: &str, loader: Loader) -> Option<String> {
    list_profiles(dirs).into_iter().find(|p| p.mc == mc && p.loader == loader).map(|p| p.id)
}

#[derive(Deserialize)]
struct FabricEntry { loader: FabricLoader }
#[derive(Deserialize)]
struct FabricLoader { version: String, #[serde(default)] stable: Option<bool> }
#[derive(Deserialize)]
struct Promos { promos: std::collections::HashMap<String, String> }
#[derive(Deserialize)]
struct NeoVersions { versions: Vec<String> }

/// Префикс версий NeoForge для Minecraft: 1.21.1 → "21.1.", 1.21 → "21.0." (с 1.20.2).
pub fn neoforge_prefix(mc: &str) -> Option<String> {
    let mut p = mc.split('.');
    if p.next()? != "1" { return None; }
    let major: u32 = p.next()?.parse().ok()?;
    let minor: u32 = p.next().map(|m| m.parse().ok()).unwrap_or(Some(0))?;
    if major < 20 || (major == 20 && minor < 2) { return None; }
    Some(format!("{major}.{minor}."))
}

async fn get_json<T: serde::de::DeserializeOwned>(c: &reqwest::Client, url: &str) -> Result<T> {
    Ok(c.get(url).send().await?.error_for_status()?.json().await?)
}

/// Последняя подходящая версия загрузчика для этой версии Minecraft. None — не поддерживается.
pub async fn latest_loader_version(c: &reqwest::Client, mc: &str, loader: Loader) -> Result<Option<String>> {
    Ok(match loader {
        Loader::Vanilla => None,
        Loader::Fabric | Loader::Quilt => {
            let base = if loader == Loader::Fabric { "https://meta.fabricmc.net/v2" } else { "https://meta.quiltmc.org/v3" };
            let r = c.get(format!("{base}/versions/loader/{mc}")).send().await?;
            if !r.status().is_success() { return Ok(None); }
            let list: Vec<FabricEntry> = r.json().await?;
            list.iter().find(|e| e.loader.stable.unwrap_or(!e.loader.version.contains('-') && !e.loader.version.contains("beta")))
                .or(list.first()).map(|e| e.loader.version.clone())
        }
        Loader::Forge => {
            let p: Promos = get_json(c, "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json").await?;
            p.promos.get(&format!("{mc}-recommended")).or(p.promos.get(&format!("{mc}-latest"))).cloned()
        }
        Loader::NeoForge => {
            let Some(prefix) = neoforge_prefix(mc) else { return Ok(None) };
            let v: NeoVersions = get_json(c, "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge").await?;
            let m: Vec<&String> = v.versions.iter().filter(|x| x.starts_with(&prefix)).collect();
            m.iter().rev().find(|x| !x.contains("beta") && !x.contains("alpha")).or(m.last()).map(|s| s.to_string())
        }
    })
}

async fn save_profile_json(c: &reqwest::Client, dirs: &Dirs, url: &str) -> Result<String> {
    let bytes = download_bytes(c, url).await?;
    let v: serde_json::Value = serde_json::from_slice(&bytes)?;
    let id = v["id"].as_str().ok_or_else(|| Error::Other("в профиле нет id".into()))?.to_string();
    let path = dirs.version_json(&id);
    tokio::fs::create_dir_all(path.parent().unwrap()).await?;
    tokio::fs::write(&path, bytes).await?;
    Ok(id)
}

fn installer_url(mc: &str, loader: Loader, ver: &str) -> String {
    match loader {
        Loader::Forge => format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{mc}-{ver}/forge-{mc}-{ver}-installer.jar"),
        _ => format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{ver}/neoforge-{ver}-installer.jar"),
    }
}

/// Ставит загрузчик и возвращает id готового профиля. Ванильная версия `mc` должна быть уже установлена.
pub async fn install_loader(c: &reqwest::Client, dirs: &Dirs, mc: &str, loader: Loader, java: &Path, progress: Arc<Progress>) -> Result<String> {
    let ver = latest_loader_version(c, mc, loader).await?
        .ok_or_else(|| Error::Other(format!("{} не поддерживает Minecraft {mc}", loader.label())))?;
    progress.set_stage(&format!("Установка {} {ver}", loader.label()));
    match loader {
        Loader::Vanilla => Err(Error::Other("Vanilla не требует загрузчика".into())),
        Loader::Fabric => save_profile_json(c, dirs, &format!("https://meta.fabricmc.net/v2/versions/loader/{mc}/{ver}/profile/json")).await,
        Loader::Quilt => save_profile_json(c, dirs, &format!("https://meta.quiltmc.org/v3/versions/loader/{mc}/{ver}/profile/json")).await,
        Loader::Forge | Loader::NeoForge => {
            let before: std::collections::HashSet<String> = list_profiles(dirs).into_iter().map(|p| p.id).collect();
            let jar = dirs.root.join("cache").join(format!("{}-{mc}-{ver}-installer.jar", loader.key()));
            if !jar.exists() {
                tokio::fs::create_dir_all(jar.parent().unwrap()).await?;
                tokio::fs::write(&jar, download_bytes(c, &installer_url(mc, loader, &ver)).await?).await?;
            }
            // Инсталлятор требует launcher_profiles.json в целевой папке.
            let lp = dirs.root.join("launcher_profiles.json");
            if !lp.exists() { tokio::fs::write(&lp, br#"{"profiles":{}}"#).await?; }
            progress.set_stage(&format!("{}: работает установщик, это может занять пару минут", loader.label()));
            let out = run_installer(java, &jar, &dirs.root).await?;
            let after = list_profiles(dirs);
            after.into_iter().find(|p| !before.contains(&p.id) && p.mc == mc).map(|p| p.id)
                .or_else(|| find_profile(dirs, mc, loader))
                .ok_or_else(|| Error::Other(format!("Установщик не создал профиль. {}", out.lines().rev().take(3).collect::<Vec<_>>().join(" | "))))
        }
    }
}

async fn run_installer(java: &Path, jar: &PathBuf, root: &Path) -> Result<String> {
    let mut cmd = tokio::process::Command::new(java);
    cmd.arg("-jar").arg(jar).arg("--installClient").arg(root).current_dir(root);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let o = cmd.output().await?;
    let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    if !o.status.success() { return Err(Error::Other(format!("Установщик завершился с ошибкой: {}", text.lines().rev().take(3).collect::<Vec<_>>().join(" | ")))); }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detects_loaders() {
        assert_eq!(id_loader("fabric-loader-0.16.9-1.21.4"), Some(Loader::Fabric));
        assert_eq!(id_loader("quilt-loader-0.27.0-1.21"), Some(Loader::Quilt));
        assert_eq!(id_loader("1.20.1-forge-47.3.0"), Some(Loader::Forge));
        assert_eq!(id_loader("neoforge-21.1.77"), Some(Loader::NeoForge));
        assert_eq!(id_loader("1.21.4"), None);
    }
    #[test]
    fn neoforge_versions() {
        assert_eq!(neoforge_prefix("1.21.1").as_deref(), Some("21.1."));
        assert_eq!(neoforge_prefix("1.21").as_deref(), Some("21.0."));
        assert_eq!(neoforge_prefix("1.20.4").as_deref(), Some("20.4."));
        assert_eq!(neoforge_prefix("1.20.1"), None);
        assert_eq!(neoforge_prefix("1.8.9"), None);
    }
    #[test]
    fn finds_profiles() {
        let dirs = Dirs::new(std::env::temp_dir().join("kbok-loaders"));
        let _ = std::fs::remove_dir_all(&dirs.root);
        for (id, parent) in [("fabric-loader-0.16.9-1.21.4", "1.21.4"), ("1.20.1-forge-47.3.0", "1.20.1")] {
            std::fs::create_dir_all(dirs.versions().join(id)).unwrap();
            std::fs::write(dirs.version_json(id), format!(r#"{{"id":"{id}","inheritsFrom":"{parent}"}}"#)).unwrap();
        }
        assert_eq!(find_profile(&dirs, "1.21.4", Loader::Fabric).as_deref(), Some("fabric-loader-0.16.9-1.21.4"));
        assert!(find_profile(&dirs, "1.21.4", Loader::Forge).is_none());
        assert_eq!(list_profiles(&dirs).len(), 2);
    }
}
