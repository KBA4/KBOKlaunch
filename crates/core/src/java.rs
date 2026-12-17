use crate::{dirs::Dirs, download::download_bytes, Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn exe() -> &'static str { if cfg!(windows) { "java.exe" } else { "java" } }

/// Мажорная версия Java по `java -version`.
pub fn java_major(java: &Path) -> Option<u32> {
    let mut cmd = std::process::Command::new(java);
    cmd.arg("-version");
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; cmd.creation_flags(0x0800_0000); }
    let out = cmd.output().ok()?;
    let text = String::from_utf8_lossy(&out.stderr).to_string();
    let q = text.split('"').nth(1)?;
    let mut parts = q.split(|c| c == '.' || c == '_' || c == '-');
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 { parts.next()?.parse().ok() } else { Some(first) }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JavaInstall { pub path: PathBuf, pub major: u32 }

fn parse_version(v: &str) -> Option<u32> {
    let mut parts = v.trim().trim_matches('"').split(|c| c == '.' || c == '_' || c == '-' || c == '+');
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 { parts.next()?.parse().ok() } else { Some(first) }
}

/// Версия из файла `release` рядом с java: быстро, без запуска процесса.
fn major_from_release(java: &Path) -> Option<u32> {
    let home = java.parent()?.parent()?;
    let text = std::fs::read_to_string(home.join("release")).ok()?;
    text.lines().find_map(|l| l.strip_prefix("JAVA_VERSION=")).and_then(parse_version)
}

fn scan(root: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if depth == 0 { return; }
    for rel in ["bin", "Contents/Home/bin"] {
        let p = root.join(rel).join(exe());
        if p.is_file() { out.push(p); return; }
    }
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { scan(&p, depth - 1, out); }
        }
    }
}

fn env_path(k: &str) -> Option<PathBuf> { std::env::var_os(k).map(PathBuf::from) }

fn candidate_paths(dirs: &Dirs) -> Vec<PathBuf> {
    let mut found = Vec::new();
    scan(&dirs.runtime(), 3, &mut found);
    if let Some(h) = env_path("JAVA_HOME") { let p = h.join("bin").join(exe()); if p.is_file() { found.push(p); } }
    if let Some(path) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path) { let p = d.join(exe()); if p.is_file() { found.push(p); } }
    }
    let home = env_path("HOME").or_else(|| env_path("USERPROFILE"));
    let mut roots: Vec<(PathBuf, u32)> = Vec::new();
    if cfg!(windows) {
        let vendors = ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "BellSoft", "Amazon Corretto", "Semeru", "AdoptOpenJDK", "Eclipse Foundation", "OpenJDK"];
        for var in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Some(pf) = env_path(var) { for v in vendors { roots.push((pf.join(v), 2)); } }
        }
        if let Some(l) = env_path("LOCALAPPDATA") {
            roots.push((l.join("Programs"), 3));
            roots.push((l.join("Packages/Microsoft.4297127D64EC6_8wekyb3d8bbwe/LocalCache/Local/runtime"), 4));
        }
        if let Some(a) = env_path("APPDATA") {
            roots.push((a.join(".minecraft/runtime"), 4));   // официальный лаунчер
            roots.push((a.join("PrismLauncher/java"), 3));
            roots.push((a.join("ModrinthApp/meta/java_versions"), 3));
        }
    } else {
        for r in ["/usr/lib/jvm", "/Library/Java/JavaVirtualMachines", "/opt/homebrew/opt", "/usr/local/opt"] { roots.push((r.into(), 2)); }
        if let Some(h) = &home {
            roots.push((h.join(".sdkman/candidates/java"), 2));
            roots.push((h.join(".minecraft/runtime"), 4));
            roots.push((h.join("Library/Application Support/minecraft/runtime"), 4));
        }
    }
    for (r, d) in roots { scan(&r, d, &mut found); }
    found
}

fn cache_file(dirs: &Dirs) -> PathBuf { dirs.root.join("java_cache.json") }

/// Ищет все Java на компьютере. Результат кэшируется в java_cache.json,
/// поэтому повторные запуски не сканируют диск и не запускают java -version.
pub fn detect(dirs: &Dirs, force: bool) -> Vec<JavaInstall> {
    if !force {
        if let Some(c) = std::fs::read(cache_file(dirs)).ok().and_then(|b| serde_json::from_slice::<Vec<JavaInstall>>(&b).ok()) {
            let alive: Vec<_> = c.into_iter().filter(|j| j.path.is_file()).collect();
            if !alive.is_empty() { return alive; }
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut list = Vec::new();
    for p in candidate_paths(dirs) {
        let key = std::fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
        if !seen.insert(key) { continue; }
        if let Some(major) = major_from_release(&p).or_else(|| java_major(&p)) {
            list.push(JavaInstall { path: p, major });
        }
    }
    let _ = std::fs::create_dir_all(&dirs.root);
    if let Ok(b) = serde_json::to_vec_pretty(&list) { let _ = std::fs::write(cache_file(dirs), b); }
    list
}

fn pick(list: &[JavaInstall], required: u32) -> Option<PathBuf> {
    if let Some(j) = list.iter().find(|j| j.major == required) { return Some(j.path.clone()); }
    if required <= 8 { return None; } // старые версии/Forge ломаются на новой Java
    list.iter().filter(|j| j.major > required).min_by_key(|j| j.major).map(|j| j.path.clone())
}

/// Подходящая Java: сначала из кэша, потом полный поиск по диску.
pub fn find_java(dirs: &Dirs, required: u32) -> Option<PathBuf> {
    pick(&detect(dirs, false), required).or_else(|| pick(&detect(dirs, true), required))
}

fn runtime_java(dirs: &Dirs, major: u32) -> Option<PathBuf> {
    let mut v = Vec::new();
    scan(&dirs.runtime().join(format!("java-{major}")), 2, &mut v);
    v.into_iter().next()
}

/// Скачивает JRE Temurin (Adoptium) нужной версии в runtime/java-<major>.
pub async fn download_java(client: &reqwest::Client, dirs: &Dirs, major: u32) -> Result<PathBuf> {
    let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "mac" } else { "linux" };
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" };
    let url = format!("https://api.adoptium.net/v3/binary/latest/{major}/ga/{os}/{arch}/jre/hotspot/normal/eclipse");
    let bytes = download_bytes(client, &url).await?;
    let dest = dirs.runtime().join(format!("java-{major}"));
    let _ = std::fs::remove_dir_all(&dest);
    std::fs::create_dir_all(&dest)?;
    let d2 = dest.clone();
    let is_zip = cfg!(windows);
    tokio::task::spawn_blocking(move || -> Result<()> {
        if is_zip {
            let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
            for i in 0..z.len() {
                let mut f = z.by_index(i)?;
                let Some(rel) = f.enclosed_name().map(|p| p.to_path_buf()) else { continue };
                let rel: PathBuf = rel.components().skip(1).collect(); // убираем верхнюю папку jdk-xx
                if rel.as_os_str().is_empty() { continue; }
                let out = d2.join(rel);
                if f.is_dir() { std::fs::create_dir_all(&out)?; continue; }
                if let Some(p) = out.parent() { std::fs::create_dir_all(p)?; }
                std::io::copy(&mut f, &mut std::fs::File::create(out)?)?;
            }
        } else {
            let gz = flate2::read::GzDecoder::new(std::io::Cursor::new(bytes));
            let mut ar = tar::Archive::new(gz);
            for e in ar.entries()? {
                let mut e = e?;
                let rel: PathBuf = e.path()?.components().skip(1).collect();
                if rel.as_os_str().is_empty() { continue; }
                let out = d2.join(rel);
                if let Some(p) = out.parent() { std::fs::create_dir_all(p)?; }
                e.unpack(out)?;
            }
        }
        Ok(())
    }).await.map_err(|e| Error::Other(e.to_string()))??;
    let _ = std::fs::remove_file(cache_file(dirs));
    runtime_java(dirs, major).ok_or_else(|| Error::Other("Java скачана, но java не найден".into()))
}

#[derive(Deserialize)]
struct Available { most_recent_feature_release: u32 }

/// Самая свежая мажорная версия Java, доступная в Adoptium.
pub async fn latest_java_major(client: &reqwest::Client) -> Result<u32> {
    let a: Available = client.get("https://api.adoptium.net/v3/info/available_releases").send().await?.error_for_status()?.json().await?;
    Ok(a.most_recent_feature_release)
}

#[cfg(test)]
mod latest_tests {
    use super::*;
    #[test]
    fn parses_available_releases() {
        let a: Available = serde_json::from_str(r#"{"available_lts_releases":[8,11,17,21],"available_releases":[8,11,17,21,25],"most_recent_feature_release":25,"most_recent_lts":21}"#).unwrap();
        assert_eq!(a.most_recent_feature_release, 25);
    }
}
