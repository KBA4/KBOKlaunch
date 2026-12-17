//! Локальный сервер скинов и плащей (совместим с authlib-injector / Yggdrasil).
//!
//! Игра с агентом authlib-injector вместо серверов Mojang спрашивает профили у нас.
//! Для офлайн-игроков UUID считается из ника, поэтому мы храним словарь «ник → UUID»:
//! свои аккаунты, друзья, замеченные в игре ники. Скин/плащ берём из локальной библиотеки,
//! иначе из Ely.by и Mojang по нику.
use crate::{auth::offline_uuid, dirs::Dirs, download::download_bytes, Error, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use sha1::{Digest as _, Sha1};
use sha2::Sha256;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const INJECTOR_VERSION: &str = "1.2.8";
pub const INJECTOR_URL: &str = "https://github.com/yushijinhun/authlib-injector/releases/download/v1.2.8/authlib-injector-1.2.8.jar";
pub const INJECTOR_SHA256: &str = "9c7f4343e6c82034958ffb48c14a2cb0c85928be7283103ce17da00c6d5a7b10";

/// Скачивает authlib-injector (один раз) и проверяет контрольную сумму.
pub async fn ensure_injector(c: &reqwest::Client, dirs: &Dirs) -> Result<PathBuf> {
    let path = dirs.root.join("cache").join(format!("authlib-injector-{INJECTOR_VERSION}.jar"));
    if let Ok(b) = std::fs::read(&path) { if hex::encode(Sha256::digest(&b)) == INJECTOR_SHA256 { return Ok(path); } }
    let bytes = download_bytes(c, INJECTOR_URL).await?;
    if hex::encode(Sha256::digest(&bytes)) != INJECTOR_SHA256 { return Err(Error::Other("authlib-injector: контрольная сумма не совпала".into())); }
    tokio::fs::create_dir_all(path.parent().unwrap()).await?;
    tokio::fs::write(&path, bytes).await?;
    Ok(path)
}

/// Игрок, которого сервер умеет «одевать». Файлы могут отсутствовать — тогда ищем в интернете.
#[derive(Clone, Debug, Default)]
pub struct KnownPlayer {
    pub name: String,
    pub skin: Option<PathBuf>,
    pub slim: bool,
    pub cape: Option<PathBuf>,
}

#[derive(Clone)]
struct UpTex { skin: Option<(Arc<Vec<u8>>, bool)>, cape: Option<Arc<Vec<u8>>> }

pub struct SkinState {
    client: reqwest::Client,
    players: Mutex<HashMap<String, KnownPlayer>>, // ключ — UUID без дефисов
    textures: Mutex<HashMap<String, Arc<Vec<u8>>>>,
    up_cache: Mutex<HashMap<String, (Instant, Option<UpTex>)>>,
    pub use_ely: std::sync::atomic::AtomicBool,
    pub use_mojang: std::sync::atomic::AtomicBool,
    port: AtomicU16,
}

pub fn undashed(uuid: &str) -> String { uuid.replace('-', "").to_lowercase() }

impl SkinState {
    pub fn new(client: reqwest::Client, ely: bool, mojang: bool) -> Arc<Self> {
        Arc::new(SkinState {
            client, players: Mutex::new(HashMap::new()), textures: Mutex::new(HashMap::new()), up_cache: Mutex::new(HashMap::new()),
            use_ely: ely.into(), use_mojang: mojang.into(), port: AtomicU16::new(0),
        })
    }
    pub fn port(&self) -> u16 { self.port.load(Ordering::Relaxed) }

    /// Полностью заменяет список известных игроков.
    pub fn set_players(&self, list: Vec<KnownPlayer>) {
        let mut m = HashMap::new();
        for p in list { if !p.name.trim().is_empty() { m.insert(undashed(&offline_uuid(&p.name)), p); } }
        *self.players.lock().unwrap() = m;
    }
    /// Добавляет ник без локальных файлов (скин будет искаться в сети).
    pub fn learn_name(&self, name: &str) -> bool {
        let id = undashed(&offline_uuid(name));
        let mut m = self.players.lock().unwrap();
        if m.contains_key(&id) { return false; }
        m.insert(id, KnownPlayer { name: name.into(), ..Default::default() });
        true
    }
    pub fn known_count(&self) -> usize { self.players.lock().unwrap().len() }

    fn register(&self, bytes: Arc<Vec<u8>>) -> String {
        let h = hex::encode(Sha1::digest(bytes.as_slice()));
        self.textures.lock().unwrap().insert(h.clone(), bytes);
        format!("http://127.0.0.1:{}/textures/{h}.png", self.port())
    }

    async fn upstream(&self, name: &str) -> Option<UpTex> {
        let key = name.to_lowercase();
        if let Some((t, v)) = self.up_cache.lock().unwrap().get(&key) { if t.elapsed() < Duration::from_secs(600) { return v.clone(); } }
        let mut found: Option<UpTex> = None;
        if self.use_ely.load(Ordering::Relaxed) { found = self.fetch_ely(name).await; }
        if found.is_none() && self.use_mojang.load(Ordering::Relaxed) { found = self.fetch_mojang(name).await; }
        self.up_cache.lock().unwrap().insert(key, (Instant::now(), found.clone()));
        found
    }

    async fn get_png(&self, url: &str) -> Option<Arc<Vec<u8>>> {
        let r = self.client.get(url).timeout(Duration::from_secs(6)).send().await.ok()?;
        if !r.status().is_success() { return None; }
        let b = r.bytes().await.ok()?;
        if b.len() < 8 || b.len() > 2_000_000 || &b[..4] != b"\x89PNG" { return None; }
        Some(Arc::new(b.to_vec()))
    }

    async fn from_textures_json(&self, v: &Value) -> Option<UpTex> {
        let skin = match v["SKIN"]["url"].as_str() {
            Some(u) => self.get_png(u).await.map(|b| (b, v["SKIN"]["metadata"]["model"].as_str() == Some("slim"))),
            None => None,
        };
        let cape = match v["CAPE"]["url"].as_str() { Some(u) => self.get_png(u).await, None => None };
        if skin.is_none() && cape.is_none() { None } else { Some(UpTex { skin, cape }) }
    }

    async fn fetch_ely(&self, name: &str) -> Option<UpTex> {
        let r = self.client.get(format!("https://skinsystem.ely.by/textures/{name}")).timeout(Duration::from_secs(6)).send().await.ok()?;
        if r.status().as_u16() != 200 { return None; }
        let v: Value = r.json().await.ok()?;
        self.from_textures_json(&v).await
    }

    async fn fetch_mojang(&self, name: &str) -> Option<UpTex> {
        let r = self.client.get(format!("https://api.mojang.com/users/profiles/minecraft/{name}")).timeout(Duration::from_secs(6)).send().await.ok()?;
        if r.status().as_u16() != 200 { return None; }
        let id = r.json::<Value>().await.ok()?["id"].as_str()?.to_string();
        let p: Value = self.client.get(format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}")).timeout(Duration::from_secs(6)).send().await.ok()?.json().await.ok()?;
        let val = p["properties"].as_array()?.iter().find(|x| x["name"] == "textures")?["value"].as_str()?.to_string();
        let tex: Value = serde_json::from_slice(&STANDARD.decode(val).ok()?).ok()?;
        self.from_textures_json(&tex["textures"]).await
    }

    /// Профиль в формате Yggdrasil или None, если для этого UUID ничего нет.
    pub async fn profile(&self, id: &str) -> Option<Value> {
        let id = undashed(id);
        let p = self.players.lock().unwrap().get(&id)?.clone();
        let local_skin = p.skin.as_ref().and_then(|f| std::fs::read(f).ok()).map(|b| (Arc::new(b), p.slim));
        let local_cape = p.cape.as_ref().and_then(|f| std::fs::read(f).ok()).map(Arc::new);
        let up = if local_skin.is_none() || local_cape.is_none() { self.upstream(&p.name).await } else { None };
        let skin = local_skin.or_else(|| up.as_ref().and_then(|u| u.skin.clone()));
        let cape = local_cape.or_else(|| up.as_ref().and_then(|u| u.cape.clone()));
        if skin.is_none() && cape.is_none() { return None; }
        let mut tex = serde_json::Map::new();
        if let Some((b, slim)) = skin {
            let mut s = json!({"url": self.register(b)});
            if slim { s["metadata"] = json!({"model": "slim"}); }
            tex.insert("SKIN".into(), s);
        }
        if let Some(b) = cape { tex.insert("CAPE".into(), json!({"url": self.register(b)})); }
        let ts = SystemTimeExt::millis();
        let value = json!({"timestamp": ts, "profileId": id, "profileName": p.name, "textures": tex});
        Some(json!({"id": id, "name": p.name, "properties": [{"name": "textures", "value": STANDARD.encode(serde_json::to_vec(&value).ok()?)}]}))
    }

    fn texture(&self, hash: &str) -> Option<Arc<Vec<u8>>> { self.textures.lock().unwrap().get(hash).cloned() }

    fn lookup_names(&self, names: &[String]) -> Vec<Value> {
        let m = self.players.lock().unwrap();
        names.iter().filter_map(|n| {
            let id = undashed(&offline_uuid(n));
            m.get(&id).map(|p| json!({"id": id, "name": p.name}))
        }).collect()
    }
}

struct SystemTimeExt;
impl SystemTimeExt { fn millis() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) } }

pub fn meta() -> Value {
    json!({
        "meta": {"serverName": "KBOKlaunch", "implementationName": "KBOKlaunch", "implementationVersion": env!("CARGO_PKG_VERSION"),
                 "feature.non_email_login": true, "feature.no_mojang_namespace": false},
        "skinDomains": ["127.0.0.1", "localhost"]
    })
}

/// Запускает сервер на свободном порту (повторный вызов вернёт тот же порт).
pub async fn start(state: Arc<SkinState>) -> Result<u16> {
    if state.port() != 0 { return Ok(state.port()); }
    let l = TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = l.local_addr()?.port();
    state.port.store(port, Ordering::Relaxed);
    tokio::spawn(async move {
        loop {
            let Ok((s, _)) = l.accept().await else { continue };
            let st = state.clone();
            tokio::spawn(async move { let _ = handle(s, st).await; });
        }
    });
    Ok(port)
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> { h.windows(n.len()).position(|w| w == n) }

async fn handle(mut s: TcpStream, st: Arc<SkinState>) -> std::io::Result<()> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        let n = s.read(&mut tmp).await?;
        if n == 0 { return Ok(()); }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(p) = find(&buf, b"\r\n\r\n") { break p; }
        if buf.len() > 65536 { return Ok(()); }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.lines();
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or("/"));
    let clen: usize = lines.filter_map(|l| l.split_once(':')).find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.trim().parse().ok()).unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < clen.min(65536) { let n = s.read(&mut tmp).await?; if n == 0 { break; } body.extend_from_slice(&tmp[..n]); }
    let path = target.split('?').next().unwrap_or("/");
    let (status, ctype, out): (u16, &str, Vec<u8>) = route(&st, method, path, &body).await;
    let reason = match status { 200 => "OK", 204 => "No Content", _ => "Not Found" };
    let head = format!("HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", out.len());
    s.write_all(head.as_bytes()).await?;
    s.write_all(&out).await?;
    s.shutdown().await
}

async fn route(st: &Arc<SkinState>, method: &str, path: &str, body: &[u8]) -> (u16, &'static str, Vec<u8>) {
    const JSON: &str = "application/json; charset=utf-8";
    let ok = |v: Value| (200u16, JSON, serde_json::to_vec(&v).unwrap_or_default());
    if method == "GET" && (path == "/" || path.is_empty()) { return ok(meta()); }
    if method == "GET" {
        if let Some(id) = path.strip_prefix("/sessionserver/session/minecraft/profile/") {
            return match st.profile(id).await { Some(p) => ok(p), None => (204, JSON, vec![]) };
        }
        if let Some(h) = path.strip_prefix("/textures/").and_then(|x| x.strip_suffix(".png")) {
            return match st.texture(h) { Some(b) => (200, "image/png", b.to_vec()), None => (404, JSON, br#"{"error":"NotFound"}"#.to_vec()) };
        }
    }
    if method == "POST" && path == "/api/profiles/minecraft" {
        let names: Vec<String> = serde_json::from_slice(body).unwrap_or_default();
        return ok(Value::Array(st.lookup_names(&names)));
    }
    (404, JSON, br#"{"error":"NotFound","errorMessage":"not found"}"#.to_vec())
}

/// Ищет в строке лога ник игрока, который зашёл на сервер («Name joined the game»).
pub fn name_from_log_line(line: &str) -> Option<String> {
    let i = line.find(" joined the game")?;
    let name = line[..i].split_whitespace().last()?.trim_matches(|c| c == '<' || c == '>' || c == '[' || c == ']');
    let ok = (3..=16).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    ok.then(|| name.to_string())
}

pub fn file_in(dir: &Path, name: &Option<String>) -> Option<PathBuf> {
    name.as_ref().map(|f| dir.join(f)).filter(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_join_lines() {
        assert_eq!(name_from_log_line("[12:00:01] [Render thread/INFO]: [CHAT] Alex_01 joined the game").as_deref(), Some("Alex_01"));
        assert_eq!(name_from_log_line("[Server thread/INFO]: Steve joined the game").as_deref(), Some("Steve"));
        assert_eq!(name_from_log_line("something else"), None);
        assert_eq!(name_from_log_line("[CHAT] a joined the game"), None);
    }
}
