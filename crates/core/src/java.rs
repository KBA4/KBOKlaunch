use crate::{dirs::Dirs, download::download_bytes, Error, Result};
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

fn runtime_java(dirs: &Dirs, major: u32) -> Option<PathBuf> {
    let base = dirs.runtime().join(format!("java-{major}"));
    let direct = base.join("bin").join(exe());
    if direct.exists() { return Some(direct); }
    std::fs::read_dir(&base).ok()?.flatten().map(|e| e.path().join("bin").join(exe())).find(|p| p.exists())
}

/// Ищет подходящую Java: своя (скачанная лаунчером) → JAVA_HOME → PATH.
/// Для Java 8 нужна именно 8-я (старые версии/Forge ломаются на новее), иначе — не ниже требуемой.
pub fn find_java(dirs: &Dirs, required: u32) -> Option<PathBuf> {
    if let Some(p) = runtime_java(dirs, required) { return Some(p); }
    let mut cands: Vec<PathBuf> = Vec::new();
    if let Some(h) = std::env::var_os("JAVA_HOME") { cands.push(PathBuf::from(h).join("bin").join(exe())); }
    cands.push(PathBuf::from(exe()));
    cands.into_iter().find(|c| match java_major(c) {
        Some(m) => if required <= 8 { m == required } else { m >= required },
        None => false,
    })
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
    runtime_java(dirs, major).ok_or_else(|| Error::Other("Java скачана, но java не найден".into()))
}
