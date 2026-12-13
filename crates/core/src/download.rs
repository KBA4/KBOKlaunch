use crate::{Error, Result};
use futures_util::StreamExt;
use sha1::{Digest, Sha1};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

#[derive(Clone, Debug)]
pub struct Task {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: u64,
}

/// Общий счётчик прогресса: UI просто читает атомики раз в кадр.
#[derive(Default)]
pub struct Progress {
    pub files_done: AtomicU64,
    pub files_total: AtomicU64,
    pub bytes_done: AtomicU64,
    pub bytes_total: AtomicU64,
    pub stage: Mutex<String>,
}

impl Progress {
    pub fn set_stage(&self, s: &str) { *self.stage.lock().unwrap() = s.to_string(); }
    pub fn fraction(&self) -> f32 {
        let t = self.bytes_total.load(Relaxed).max(1) as f32;
        (self.bytes_done.load(Relaxed) as f32 / t).min(1.0)
    }
}

fn already_ok(t: &Task) -> bool {
    match std::fs::metadata(&t.path) {
        Ok(m) => t.size == 0 || m.len() == t.size,
        Err(_) => false,
    }
}

/// Параллельная загрузка с докачкой «в .part», проверкой SHA-1 и повторами.
pub async fn download_many(client: &reqwest::Client, tasks: Vec<Task>, progress: Arc<Progress>, concurrency: usize) -> Result<()> {
    let mut todo = Vec::new();
    for t in tasks {
        progress.files_total.fetch_add(1, Relaxed);
        progress.bytes_total.fetch_add(t.size, Relaxed);
        if already_ok(&t) {
            progress.files_done.fetch_add(1, Relaxed);
            progress.bytes_done.fetch_add(t.size, Relaxed);
        } else {
            todo.push(t);
        }
    }
    let sem = Arc::new(Semaphore::new(concurrency.max(1)));
    let mut set = JoinSet::new();
    for t in todo {
        let permit = sem.clone().acquire_owned().await.map_err(|e| Error::Other(e.to_string()))?;
        let (c, p) = (client.clone(), progress.clone());
        set.spawn(async move {
            let r = fetch_one(&c, &t, &p).await;
            drop(permit);
            r
        });
    }
    while let Some(res) = set.join_next().await {
        let r = res.map_err(|e| Error::Other(e.to_string())).and_then(|r| r);
        if let Err(e) = r {
            set.abort_all();
            return Err(e);
        }
    }
    Ok(())
}

async fn fetch_one(client: &reqwest::Client, t: &Task, p: &Progress) -> Result<()> {
    if let Some(dir) = t.path.parent() { tokio::fs::create_dir_all(dir).await?; }
    let mut last = None;
    for attempt in 0..3u64 {
        let mut got = 0u64;
        match try_once(client, t, p, &mut got).await {
            Ok(()) => {
                // Если сервер отдал другой размер, чем в манифесте — счётчик не должен уходить за предел.
                if t.size == 0 { p.bytes_total.fetch_add(got, Relaxed); }
                p.files_done.fetch_add(1, Relaxed);
                return Ok(());
            }
            Err(e) => {
                p.bytes_done.fetch_sub(got.min(p.bytes_done.load(Relaxed)), Relaxed);
                last = Some(e);
                tokio::time::sleep(std::time::Duration::from_millis(400 * (attempt + 1))).await;
            }
        }
    }
    Err(last.unwrap_or_else(|| Error::Other("download failed".into())))
}

async fn try_once(client: &reqwest::Client, t: &Task, p: &Progress, got: &mut u64) -> Result<()> {
    let resp = client.get(&t.url).send().await?.error_for_status()?;
    let part = t.path.with_extension("part");
    let mut f = tokio::fs::File::create(&part).await?;
    let mut hasher = Sha1::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        hasher.update(&chunk);
        f.write_all(&chunk).await?;
        *got += chunk.len() as u64;
        p.bytes_done.fetch_add(chunk.len() as u64, Relaxed);
    }
    f.flush().await?;
    drop(f);
    if let Some(expect) = &t.sha1 {
        let actual = hex::encode(hasher.finalize());
        if !actual.eq_ignore_ascii_case(expect) {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(Error::Other(format!("SHA-1 не совпал: {}", t.url)));
        }
    }
    tokio::fs::rename(&part, &t.path).await?;
    Ok(())
}

pub async fn download_bytes(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    Ok(client.get(url).send().await?.error_for_status()?.bytes().await?.to_vec())
}
