use crate::{dirs::Dirs, Error, Result};
use serde::Deserialize;
use std::collections::HashMap;

pub fn os_name() -> &'static str {
    if cfg!(target_os = "windows") { "windows" } else if cfg!(target_os = "macos") { "osx" } else { "linux" }
}
pub fn cp_sep() -> &'static str { if cfg!(windows) { ";" } else { ":" } }

#[derive(Deserialize, Clone, Debug, Default)]
pub struct DownloadInfo {
    #[serde(default)] pub sha1: Option<String>,
    #[serde(default)] pub size: u64,
    #[serde(default)] pub url: String,
    #[serde(default)] pub path: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct OsRule { pub name: Option<String>, pub arch: Option<String> }

#[derive(Deserialize, Clone, Debug)]
pub struct Rule {
    pub action: String,
    #[serde(default)] pub os: Option<OsRule>,
    #[serde(default)] pub features: Option<HashMap<String, bool>>,
}

fn rule_matches(r: &Rule) -> bool {
    if let Some(os) = &r.os {
        if let Some(n) = &os.name { if n != os_name() { return false; } }
        if let Some(a) = &os.arch {
            let ok = match a.as_str() {
                "x86" => cfg!(target_arch = "x86"),
                "arm64" | "aarch64" => cfg!(target_arch = "aarch64"),
                _ => true,
            };
            if !ok { return false; }
        }
    }
    if let Some(f) = &r.features {
        // Ни одна из опциональных фич (demo, свой размер окна, quickPlay) по умолчанию не включена.
        if f.values().any(|v| *v) { return false; }
    }
    true
}

/// Последнее подходящее правило решает; без правил — разрешено.
pub fn rules_allow(rules: &[Rule]) -> bool {
    if rules.is_empty() { return true; }
    let mut allowed = false;
    for r in rules { if rule_matches(r) { allowed = r.action == "allow"; } }
    allowed
}

#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
pub enum StringOrVec { One(String), Many(Vec<String>) }

#[derive(Deserialize, Clone, Debug)]
#[serde(untagged)]
pub enum Arg {
    Plain(String),
    Cond { #[serde(default)] rules: Vec<Rule>, value: StringOrVec },
}

impl Arg {
    pub fn values(&self) -> Vec<String> {
        match self {
            Arg::Plain(s) => vec![s.clone()],
            Arg::Cond { rules, value } => {
                if !rules_allow(rules) { return vec![]; }
                match value { StringOrVec::One(s) => vec![s.clone()], StringOrVec::Many(v) => v.clone() }
            }
        }
    }
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct Arguments {
    #[serde(default)] pub game: Vec<Arg>,
    #[serde(default)] pub jvm: Vec<Arg>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct LibDownloads {
    #[serde(default)] pub artifact: Option<DownloadInfo>,
    #[serde(default)] pub classifiers: Option<HashMap<String, DownloadInfo>>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct Library {
    pub name: String,
    #[serde(default)] pub downloads: Option<LibDownloads>,
    #[serde(default)] pub rules: Vec<Rule>,
    #[serde(default)] pub natives: Option<HashMap<String, String>>,
    #[serde(default)] pub url: Option<String>,
}

impl Library {
    /// group:artifact[:classifier] — ключ для дедупликации версий при наследовании (Fabric/Forge).
    pub fn key(&self) -> String {
        let p: Vec<&str> = self.name.split('@').next().unwrap_or("").split(':').collect();
        match p.len() {
            0..=2 => self.name.clone(),
            3 => format!("{}:{}", p[0], p[1]),
            _ => format!("{}:{}:{}", p[0], p[1], p[3]),
        }
    }
    pub fn maven_path(&self) -> String {
        let p: Vec<&str> = self.name.split('@').next().unwrap_or("").split(':').collect();
        if p.len() < 3 { return self.name.clone(); }
        let cls = p.get(3).map(|c| format!("-{c}")).unwrap_or_default();
        format!("{}/{}/{}/{}-{}{}.jar", p[0].replace('.', "/"), p[1], p[2], p[1], p[2], cls)
    }
    pub fn allowed(&self) -> bool { rules_allow(&self.rules) }

    pub fn artifact(&self) -> Option<DownloadInfo> {
        if let Some(a) = self.downloads.as_ref().and_then(|d| d.artifact.clone()) {
            if a.url.is_empty() { return None; }
            let mut a = a;
            if a.path.is_none() { a.path = Some(self.maven_path()); }
            return Some(a);
        }
        if self.natives.is_some() { return None; }
        let base = self.url.clone().unwrap_or_else(|| "https://libraries.minecraft.net/".into());
        let base = if base.ends_with('/') { base } else { format!("{base}/") };
        let path = self.maven_path();
        Some(DownloadInfo { sha1: None, size: 0, url: format!("{base}{path}"), path: Some(path) })
    }

    /// Нативы старых версий (<=1.18): classifier вида natives-windows
    pub fn native_artifact(&self) -> Option<DownloadInfo> {
        let bits = if cfg!(target_pointer_width = "64") { "64" } else { "32" };
        let cls = self.natives.as_ref()?.get(os_name())?.replace("${arch}", bits);
        let mut a = self.downloads.as_ref()?.classifiers.as_ref()?.get(&cls)?.clone();
        if a.path.is_none() {
            a.path = Some(self.maven_path().trim_end_matches(".jar").to_string() + &format!("-{cls}.jar"));
        }
        Some(a)
    }
}

#[derive(Deserialize, Clone, Debug)]
pub struct AssetIndexRef { pub id: String, pub url: String, #[serde(default)] pub sha1: Option<String>, #[serde(default)] pub size: u64 }

#[derive(Deserialize, Clone, Debug)]
pub struct JavaVersion { #[serde(rename = "majorVersion")] pub major: u32 }

#[derive(Deserialize, Clone, Debug)]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "inheritsFrom", default)] pub inherits_from: Option<String>,
    #[serde(rename = "mainClass", default)] pub main_class: Option<String>,
    #[serde(rename = "minecraftArguments", default)] pub minecraft_arguments: Option<String>,
    #[serde(default)] pub arguments: Option<Arguments>,
    #[serde(default)] pub libraries: Vec<Library>,
    #[serde(rename = "assetIndex", default)] pub asset_index: Option<AssetIndexRef>,
    #[serde(default)] pub downloads: Option<HashMap<String, DownloadInfo>>,
    #[serde(rename = "javaVersion", default)] pub java_version: Option<JavaVersion>,
    #[serde(rename = "type", default)] pub kind: Option<String>,
    #[serde(default)] pub jar: Option<String>,
}

/// Версия после слияния с родителем (inheritsFrom).
#[derive(Clone, Debug)]
pub struct Resolved {
    pub id: String,
    pub jar_id: String,
    pub main_class: String,
    pub jvm_args: Vec<Arg>,
    pub game_args: Vec<Arg>,
    pub legacy_args: Option<String>,
    pub libraries: Vec<Library>,
    pub asset_index: Option<AssetIndexRef>,
    pub client: Option<DownloadInfo>,
    pub java_major: Option<u32>,
    pub kind: String,
}

pub fn read_json(dirs: &Dirs, id: &str) -> Result<VersionJson> {
    let p = dirs.version_json(id);
    let data = std::fs::read(&p).map_err(|e| Error::Other(format!("нет {}: {e}", p.display())))?;
    Ok(serde_json::from_slice(&data)?)
}

pub fn resolve(dirs: &Dirs, id: &str) -> Result<Resolved> {
    let raw = read_json(dirs, id)?;
    let mut r = match &raw.inherits_from {
        Some(p) => resolve(dirs, p)?,
        None => Resolved {
            id: id.into(), jar_id: id.into(), main_class: String::new(), jvm_args: vec![], game_args: vec![],
            legacy_args: None, libraries: vec![], asset_index: None, client: None, java_major: None, kind: "release".into(),
        },
    };
    r.id = raw.id.clone();
    if raw.inherits_from.is_none() { r.jar_id = raw.jar.clone().unwrap_or_else(|| raw.id.clone()); }
    if let Some(m) = raw.main_class { r.main_class = m; }
    if let Some(a) = raw.arguments { r.jvm_args.extend(a.jvm); r.game_args.extend(a.game); }
    if let Some(s) = raw.minecraft_arguments { r.legacy_args = Some(s); }
    let mut libs = raw.libraries;
    libs.extend(r.libraries);
    r.libraries = libs;
    if raw.asset_index.is_some() { r.asset_index = raw.asset_index; }
    if let Some(c) = raw.downloads.and_then(|d| d.get("client").cloned()) { r.client = Some(c); }
    if let Some(j) = raw.java_version { r.java_major = Some(j.major); }
    if let Some(k) = raw.kind { r.kind = k; }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rules_last_match_wins() {
        let r: Vec<Rule> = serde_json::from_str(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#).unwrap();
        assert_eq!(rules_allow(&r), os_name() != "osx");
    }
    #[test]
    fn features_off_by_default() {
        let r: Vec<Rule> = serde_json::from_str(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#).unwrap();
        assert!(!rules_allow(&r));
    }
    #[test]
    fn fabric_lib_maven() {
        let l: Library = serde_json::from_str(r#"{"name":"net.fabricmc:fabric-loader:0.16.0","url":"https://maven.fabricmc.net/"}"#).unwrap();
        let a = l.artifact().unwrap();
        assert_eq!(a.url, "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.16.0/fabric-loader-0.16.0.jar");
        assert_eq!(l.key(), "net.fabricmc:fabric-loader");
    }
    #[test]
    fn lwjgl_native_key() {
        let l: Library = serde_json::from_str(r#"{"name":"org.lwjgl:lwjgl:3.3.3:natives-windows"}"#).unwrap();
        assert_eq!(l.key(), "org.lwjgl:lwjgl:natives-windows");
    }
}
