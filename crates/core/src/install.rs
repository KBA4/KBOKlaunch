use crate::download::{download_bytes, download_many, Progress, Task};
use crate::manifest::fetch_manifest;
use crate::version::{read_json, resolve, Resolved};
use crate::{dirs::Dirs, Error, Result};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Deserialize)]
struct AssetObject { hash: String, size: u64 }
#[derive(Deserialize)]
struct AssetIndex { objects: HashMap<String, AssetObject> }

/// Гарантирует, что JSON версии (и её родителей) лежит на диске.
async fn ensure_json(client: &reqwest::Client, dirs: &Dirs, id: &str) -> Result<()> {
    let mut cur = id.to_string();
    loop {
        let path = dirs.version_json(&cur);
        if !path.exists() {
            let manifest = fetch_manifest(client).await?;
            let e = manifest.versions.iter().find(|v| v.id == cur)
                .ok_or_else(|| Error::Other(format!("версия {cur} не найдена")))?;
            let bytes = download_bytes(client, &e.url).await?;
            tokio::fs::create_dir_all(path.parent().unwrap()).await?;
            tokio::fs::write(&path, bytes).await?;
        }
        match read_json(dirs, &cur)?.inherits_from {
            Some(p) => cur = p,
            None => return Ok(()),
        }
    }
}

/// Скачивает всё нужное для запуска версии: jar, библиотеки, ассеты, нативы.
pub async fn install_version(client: &reqwest::Client, dirs: &Dirs, id: &str, progress: Arc<Progress>) -> Result<Resolved> {
    progress.set_stage("Манифест версии");
    ensure_json(client, dirs, id).await?;
    let r = resolve(dirs, id)?;

    let mut tasks: Vec<Task> = Vec::new();
    let mut natives_jars = Vec::new();

    if let Some(c) = &r.client {
        tasks.push(Task { url: c.url.clone(), path: dirs.version_jar(&r.jar_id), sha1: c.sha1.clone(), size: c.size });
    }
    let mut seen = HashSet::new();
    for lib in r.libraries.iter().filter(|l| l.allowed()) {
        if let Some(a) = lib.artifact() {
            if seen.insert(lib.key()) || lib.natives.is_some() {
                tasks.push(Task { url: a.url, path: dirs.libraries().join(a.path.unwrap()), sha1: a.sha1, size: a.size });
            }
        }
        if let Some(n) = lib.native_artifact() {
            let path = dirs.libraries().join(n.path.clone().unwrap());
            tasks.push(Task { url: n.url, path: path.clone(), sha1: n.sha1, size: n.size });
            natives_jars.push(path);
        }
    }

    // Индекс ассетов нужен до списка объектов.
    if let Some(ai) = &r.asset_index {
        progress.set_stage("Индекс ассетов");
        let idx_path = dirs.assets().join("indexes").join(format!("{}.json", ai.id));
        if !idx_path.exists() {
            let bytes = download_bytes(client, &ai.url).await?;
            tokio::fs::create_dir_all(idx_path.parent().unwrap()).await?;
            tokio::fs::write(&idx_path, bytes).await?;
        }
        let idx: AssetIndex = serde_json::from_slice(&tokio::fs::read(&idx_path).await?)?;
        let mut hashes = HashSet::new();
        for o in idx.objects.values() {
            if hashes.insert(o.hash.clone()) {
                let pre = &o.hash[..2];
                tasks.push(Task {
                    url: format!("https://resources.download.minecraft.net/{pre}/{}", o.hash),
                    path: dirs.assets().join("objects").join(pre).join(&o.hash),
                    sha1: Some(o.hash.clone()),
                    size: o.size,
                });
            }
        }
    }

    progress.set_stage("Загрузка файлов");
    download_many(client, tasks, progress.clone(), 48).await?;

    progress.set_stage("Распаковка нативов");
    let ndir = dirs.natives(&r.id);
    tokio::task::spawn_blocking(move || extract_natives(&natives_jars, &ndir))
        .await.map_err(|e| Error::Other(e.to_string()))??;
    progress.set_stage("Готово");
    Ok(r)
}

fn extract_natives(jars: &[std::path::PathBuf], out: &std::path::Path) -> Result<()> {
    if jars.is_empty() { return Ok(()); }
    std::fs::create_dir_all(out)?;
    for jar in jars {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(jar)?)?;
        for i in 0..zip.len() {
            let mut f = zip.by_index(i)?;
            if f.is_dir() || f.name().starts_with("META-INF") { continue; }
            let Some(name) = std::path::Path::new(f.name()).file_name().map(|n| n.to_owned()) else { continue };
            let dest = out.join(name);
            if dest.exists() { continue; }
            let mut o = std::fs::File::create(dest)?;
            std::io::copy(&mut f, &mut o)?;
        }
    }
    Ok(())
}

/// Версии, которые уже скачаны и готовы к запуску.
pub fn installed_versions(dirs: &Dirs) -> HashSet<String> {
    let mut out = HashSet::new();
    let Ok(rd) = std::fs::read_dir(dirs.versions()) else { return out };
    for e in rd.flatten() {
        let id = e.file_name().to_string_lossy().into_owned();
        let Ok(j) = read_json(dirs, &id) else { continue };
        let jar_ok = match &j.inherits_from {
            Some(p) => dirs.version_jar(p).exists(),
            None => dirs.version_jar(&id).exists(),
        };
        if jar_ok { out.insert(id); }
    }
    out
}

/// Удаляет версию: jar, json, нативы. Общие библиотеки и ассеты не трогаем,
/// ими пользуются другие версии. `with_data` дополнительно удаляет миры и настройки.
pub fn delete_version(dirs: &Dirs, id: &str, with_data: bool) -> Result<()> {
    if id.is_empty() || id.contains(['/', '\\']) || id.contains("..") {
        return Err(Error::Other("некорректное имя версии".into()));
    }
    for p in [dirs.versions().join(id), dirs.natives(id)] {
        if p.exists() { std::fs::remove_dir_all(p)?; }
    }
    if with_data {
        let p = dirs.instances().join(id);
        if p.exists() { std::fs::remove_dir_all(p)?; }
    }
    Ok(())
}
