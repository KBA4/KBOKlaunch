//! Вход через Microsoft без регистрации своего приложения.
//!
//! По умолчанию используется встроенный client id официального лаунчера и протокол библиотеки
//! RaphiMC/MinecraftAuth: device code на login.live.com → «устройство» Xbox (подписанный запрос ES256)
//! → SISU authorize → launcher/login → профиль. Если в настройках указан свой Azure client ID
//! (с дефисами), используется обычный путь через Azure AD.
use crate::{Error, Result};
use base64::{engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD}, Engine};
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use rand_core::{OsRng, RngCore};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

/// Client id официального Minecraft-лаунчера (Win32), тот же, что по умолчанию в MinecraftAuth.
pub const BUILTIN_CLIENT_ID: &str = "00000000402b5328";
const LIVE_SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
const LIVE_DEVICE_URL: &str = "https://login.live.com/oauth20_connect.srf";
const LIVE_TOKEN_URL: &str = "https://login.live.com/oauth20_token.srf";
const AAD_DEVICE_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const AAD_TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const AAD_SCOPE: &str = "XboxLive.signin offline_access";

pub fn effective_client_id(custom: &str) -> String {
    let c = custom.trim();
    if c.is_empty() { BUILTIN_CLIENT_ID.into() } else { c.into() }
}
/// Старые id вида 00000000402b5328 — live.com; GUID с дефисами — Azure AD.
pub fn is_live(client_id: &str) -> bool { !client_id.contains('-') }

#[derive(Deserialize, Clone, Debug)]
pub struct DeviceCode {
    pub user_code: String,
    pub device_code: String,
    pub verification_uri: String,
    #[serde(default = "five")] pub interval: u64,
    #[serde(default = "fifteen_min")] pub expires_in: u64,
}
fn five() -> u64 { 5 }
fn fifteen_min() -> u64 { 900 }

#[derive(Deserialize)]
struct OAuthToken { access_token: String, #[serde(default)] refresh_token: String }
#[derive(Deserialize)]
struct OAuthErr { #[serde(default)] error: String, #[serde(default)] error_description: String }

#[derive(Clone, Debug)]
pub struct McSession {
    pub name: String,
    pub uuid: String,
    pub mc_token: String,
    pub expires_at: u64,
    pub refresh_token: String,
    pub skin_url: Option<String>,
    pub skin_slim: bool,
    pub capes: Vec<McCape>,
    pub client_id: String,
    pub dev_key: String,
    pub dev_id: String,
}

pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

// ——— «Устройство» Xbox и подпись запросов ———

#[derive(Clone, Debug)]
pub struct DeviceIdentity { pub key_b64: String, pub id: String }

impl DeviceIdentity {
    pub fn generate() -> Self {
        let sk = SigningKey::random(&mut OsRng);
        let mut b = [0u8; 16];
        OsRng.fill_bytes(&mut b);
        b[6] = (b[6] & 0x0f) | 0x40;
        b[8] = (b[8] & 0x3f) | 0x80;
        let h = hex::encode(b);
        DeviceIdentity { key_b64: STANDARD.encode(sk.to_bytes()), id: format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32]) }
    }
    pub fn from_saved(key: &str, id: &str) -> Self {
        if key.is_empty() || id.is_empty() || Self::key_of(key).is_err() { Self::generate() } else { DeviceIdentity { key_b64: key.into(), id: id.into() } }
    }
    fn key_of(b64: &str) -> Result<SigningKey> {
        let bytes = STANDARD.decode(b64).map_err(|e| Error::Other(e.to_string()))?;
        SigningKey::from_slice(&bytes).map_err(|e| Error::Other(e.to_string()))
    }
    fn key(&self) -> Result<SigningKey> { Self::key_of(&self.key_b64) }
}

fn proof_key(sk: &SigningKey) -> Value {
    let p = sk.verifying_key().to_encoded_point(false);
    json!({"kty":"EC","alg":"ES256","crv":"P-256","use":"sig",
           "x": URL_SAFE_NO_PAD.encode(p.x().expect("x")), "y": URL_SAFE_NO_PAD.encode(p.y().expect("y"))})
}

/// Содержимое, которое подписывается (формат policy v1 Xbox).
pub fn signature_content(ts: i64, method: &str, path: &str, auth: &str, body: &[u8]) -> Vec<u8> {
    let mut d = Vec::new();
    d.extend_from_slice(&1i32.to_be_bytes());
    d.push(0);
    d.extend_from_slice(&ts.to_be_bytes());
    d.push(0);
    d.extend_from_slice(method.as_bytes()); d.push(0);
    d.extend_from_slice(path.as_bytes()); d.push(0);
    d.extend_from_slice(auth.as_bytes()); d.push(0);
    d.extend_from_slice(body); d.push(0);
    d
}

pub fn windows_timestamp() -> i64 { (now() as i64 + 11_644_473_600) * 10_000_000 }

pub fn signature_header(sk: &SigningKey, ts: i64, method: &str, path: &str, body: &[u8]) -> String {
    let sig: Signature = sk.sign(&signature_content(ts, method, path, "", body));
    let mut h = Vec::with_capacity(4 + 8 + 64);
    h.extend_from_slice(&1i32.to_be_bytes());
    h.extend_from_slice(&ts.to_be_bytes());
    h.extend_from_slice(&sig.to_bytes());
    STANDARD.encode(h)
}

fn short(s: &str) -> String { s.chars().take(220).collect() }

async fn signed_post(c: &reqwest::Client, url: &str, path: &str, body: &Value, sk: &SigningKey, contract: bool) -> Result<Value> {
    let text = serde_json::to_string(body)?;
    let sig = signature_header(sk, windows_timestamp(), "POST", path, text.as_bytes());
    let mut rb = c.post(url).header("Content-Type", "application/json").header("Accept", "application/json").header("Signature", sig);
    if contract { rb = rb.header("x-xbl-contract-version", "1"); }
    let r = rb.body(text).send().await?;
    let status = r.status();
    let t = r.text().await?;
    if !status.is_success() {
        let x: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
        if let Some(code) = x.get("XErr").and_then(|v| v.as_u64()) { return Err(Error::Other(xerr_message(code))); }
        return Err(Error::Other(format!("Xbox {} ответил {status}: {}", url.split('/').nth(2).unwrap_or(""), short(&t))));
    }
    Ok(serde_json::from_str(&t)?)
}

// ——— Вход ———

pub async fn start_device(c: &reqwest::Client, client_id: &str) -> Result<DeviceCode> {
    let r = if is_live(client_id) {
        c.post(LIVE_DEVICE_URL).form(&[("client_id", client_id), ("scope", LIVE_SCOPE), ("response_type", "device_code")]).send().await?
    } else {
        c.post(AAD_DEVICE_URL).form(&[("client_id", client_id), ("scope", AAD_SCOPE)]).send().await?
    };
    if !r.status().is_success() {
        let t = r.text().await.unwrap_or_default();
        let e: OAuthErr = serde_json::from_str(&t).unwrap_or(OAuthErr { error: String::new(), error_description: short(&t) });
        return Err(Error::Other(format!("Microsoft: {} {}", e.error, e.error_description.lines().next().unwrap_or(""))));
    }
    Ok(r.json().await?)
}

/// Ждёт, пока пользователь введёт код на странице Microsoft, затем проходит всю цепочку.
pub async fn finish_device(c: &reqwest::Client, client_id: &str, d: &DeviceCode) -> Result<McSession> {
    let deadline = now() + d.expires_in;
    let mut interval = d.interval.max(1);
    let url = if is_live(client_id) { LIVE_TOKEN_URL } else { AAD_TOKEN_URL };
    loop {
        if now() > deadline { return Err(Error::Other("Время на вход истекло".into())); }
        tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
        let r = c.post(url).form(&[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", client_id), ("device_code", d.device_code.as_str())]).send().await?;
        let ok = r.status().is_success();
        let t = r.text().await?;
        if ok {
            let tok: OAuthToken = serde_json::from_str(&t)?;
            return session_from_ms(c, client_id, &tok.access_token, tok.refresh_token, DeviceIdentity::generate()).await;
        }
        let e: OAuthErr = serde_json::from_str(&t).unwrap_or(OAuthErr { error: "unknown".into(), error_description: short(&t) });
        match e.error.as_str() {
            "authorization_pending" => {}
            "slow_down" => interval += 5,
            "authorization_declined" => return Err(Error::Other("Вход отклонён".into())),
            "expired_token" => return Err(Error::Other("Код устарел, начни вход заново".into())),
            other => return Err(Error::Other(format!("Microsoft: {other} {}", e.error_description.lines().next().unwrap_or("")))),
        }
    }
}

pub async fn refresh(c: &reqwest::Client, client_id: &str, refresh_token: &str, dev_key: &str, dev_id: &str) -> Result<McSession> {
    let live = is_live(client_id);
    let r = c.post(if live { LIVE_TOKEN_URL } else { AAD_TOKEN_URL }).form(&[
        ("grant_type", "refresh_token"), ("client_id", client_id), ("refresh_token", refresh_token),
        ("scope", if live { LIVE_SCOPE } else { AAD_SCOPE }),
    ]).send().await?;
    if !r.status().is_success() { return Err(Error::Other("Сессия Microsoft устарела, войди заново".into())); }
    let t: OAuthToken = r.json().await?;
    let rt = if t.refresh_token.is_empty() { refresh_token.to_string() } else { t.refresh_token };
    session_from_ms(c, client_id, &t.access_token, rt, DeviceIdentity::from_saved(dev_key, dev_id)).await
}

#[derive(Deserialize)]
struct Claims { xui: Vec<Xui> }
#[derive(Deserialize)]
struct Xui { uhs: String }
#[derive(Deserialize)]
struct XblToken { #[serde(rename = "Token")] token: String, #[serde(rename = "DisplayClaims")] claims: Claims }
#[derive(Deserialize)]
struct McLogin { access_token: String, #[serde(default)] expires_in: u64 }
#[derive(Deserialize)]
pub struct McProfile { pub id: String, pub name: String, #[serde(default)] pub skins: Vec<McSkin>, #[serde(default)] pub capes: Vec<McCape> }
#[derive(Deserialize, Clone, Debug)]
pub struct McSkin { pub url: String, #[serde(default)] pub state: String, #[serde(default)] pub variant: String }
#[derive(Deserialize, Clone, Debug)]
pub struct McCape { pub id: String, pub url: String, #[serde(default)] pub state: String, #[serde(default)] pub alias: String }

/// Плащи аккаунта (владение + какой надет).
pub async fn fetch_capes(c: &reqwest::Client, mc_token: &str) -> Result<Vec<McCape>> {
    let p: McProfile = c.get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(mc_token).send().await?.error_for_status()?.json().await?;
    Ok(p.capes)
}

/// Надевает плащ по id; None — снимает плащ.
pub async fn set_active_cape(c: &reqwest::Client, mc_token: &str, cape_id: Option<&str>) -> Result<()> {
    let url = "https://api.minecraftservices.com/minecraft/profile/capes/active";
    let r = match cape_id {
        Some(id) => c.put(url).bearer_auth(mc_token).json(&json!({"capeId": id})).send().await?,
        None => c.delete(url).bearer_auth(mc_token).send().await?,
    };
    if !r.status().is_success() { return Err(Error::Other(format!("Не удалось сменить плащ ({})", r.status()))); }
    Ok(())
}

pub fn xerr_message(code: u64) -> String {
    match code {
        2148916233 => "У этой учётной записи Microsoft нет профиля Xbox. Создай его на xbox.com и повтори".into(),
        2148916235 => "Xbox Live недоступен в твоей стране".into(),
        2148916238 => "Детский аккаунт: добавь его в семью Microsoft и разреши онлайн-игру".into(),
        c => format!("Ошибка Xbox Live ({c})"),
    }
}

fn xbl_header(t: &XblToken) -> Result<String> {
    let uhs = t.claims.xui.first().map(|x| x.uhs.clone()).ok_or_else(|| Error::Other("Пустой ответ Xbox".into()))?;
    Ok(format!("XBL3.0 x={uhs};{}", t.token))
}

async fn session_from_ms(c: &reqwest::Client, client_id: &str, ms_access: &str, refresh: String, dev: DeviceIdentity) -> Result<McSession> {
    let xtoken = if is_live(client_id) { xsts_via_sisu(c, client_id, ms_access, &dev).await? } else { xsts_via_aad(c, ms_access).await? };
    let r = c.post("https://api.minecraftservices.com/launcher/login")
        .json(&json!({"platform": "PC_LAUNCHER", "xtoken": xtoken})).send().await?;
    let st = r.status();
    let t = r.text().await?;
    if !st.is_success() { return Err(Error::Other(format!("Minecraft отклонил вход ({st}): {}", short(&t)))); }
    let login: McLogin = serde_json::from_str(&t)?;
    let pr = c.get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(&login.access_token).send().await?;
    if pr.status().as_u16() == 404 { return Err(Error::Other("На этом аккаунте нет лицензии Minecraft Java".into())); }
    let p: McProfile = pr.error_for_status()?.json().await?;
    let capes = p.capes.clone();
    let skin_slim = p.skins.iter().find(|s| s.state == "ACTIVE").or(p.skins.first()).map(|s| s.variant.eq_ignore_ascii_case("slim")).unwrap_or(false);
    let skin_url = p.skins.iter().find(|s| s.state == "ACTIVE").or(p.skins.first()).map(|s| s.url.clone());
    Ok(McSession { name: p.name, uuid: p.id, mc_token: login.access_token, expires_at: now() + login.expires_in.saturating_sub(120),
                   refresh_token: refresh, skin_url, skin_slim, capes, client_id: client_id.into(), dev_key: dev.key_b64, dev_id: dev.id })
}

/// Путь официального лаунчера: устройство Xbox → SISU authorize (подписанные запросы).
async fn xsts_via_sisu(c: &reqwest::Client, client_id: &str, ms_access: &str, dev: &DeviceIdentity) -> Result<String> {
    let sk = dev.key()?;
    let proof = proof_key(&sk);
    let device = signed_post(c, "https://device.auth.xboxlive.com/device/authenticate", "/device/authenticate", &json!({
        "Properties": {"DeviceType": "Win32", "Id": format!("{{{}}}", dev.id), "AuthMethod": "ProofOfPossession", "ProofKey": proof},
        "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT"}), &sk, true).await?;
    let device_token = device["Token"].as_str().ok_or_else(|| Error::Other("Нет токена устройства Xbox".into()))?.to_string();
    let sisu = signed_post(c, "https://sisu.xboxlive.com/authorize", "/authorize", &json!({
        "Sandbox": "RETAIL", "UseModernGamertag": true, "AppId": client_id, "AccessToken": format!("t={ms_access}"),
        "DeviceToken": device_token, "ProofKey": proof, "RelyingParty": "rp://api.minecraftservices.com/"}), &sk, false).await?;
    let auth: XblToken = serde_json::from_value(sisu["AuthorizationToken"].clone())?;
    xbl_header(&auth)
}

/// Путь для своего Azure-приложения: user/authenticate → XSTS.
async fn xsts_via_aad(c: &reqwest::Client, ms_access: &str) -> Result<String> {
    let xbl: XblToken = c.post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&json!({"Properties":{"AuthMethod":"RPS","SiteName":"user.auth.xboxlive.com","RpsTicket":format!("d={ms_access}")},
                      "RelyingParty":"http://auth.xboxlive.com","TokenType":"JWT"}))
        .send().await?.error_for_status()?.json().await?;
    let r = c.post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&json!({"Properties":{"SandboxId":"RETAIL","UserTokens":[xbl.token]},"RelyingParty":"rp://api.minecraftservices.com/","TokenType":"JWT"}))
        .send().await?;
    if r.status().as_u16() == 401 {
        let x: Value = r.json().await.unwrap_or(Value::Null);
        return Err(Error::Other(xerr_message(x.get("XErr").and_then(|v| v.as_u64()).unwrap_or(0))));
    }
    let xsts: XblToken = r.error_for_status()?.json().await?;
    xbl_header(&xsts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;

    #[test]
    fn client_id_kinds() {
        assert!(is_live(BUILTIN_CLIENT_ID));
        assert!(!is_live("11111111-2222-3333-4444-555555555555"));
        assert_eq!(effective_client_id("  "), BUILTIN_CLIENT_ID);
    }

    #[test]
    fn identity_roundtrip_and_proof_key() {
        let d = DeviceIdentity::generate();
        assert_eq!(d.id.len(), 36);
        assert_eq!(d.id.as_bytes()[14], b'4');
        let again = DeviceIdentity::from_saved(&d.key_b64, &d.id);
        assert_eq!((again.key_b64.as_str(), again.id.as_str()), (d.key_b64.as_str(), d.id.as_str()));
        let p = proof_key(&d.key().unwrap());
        assert_eq!(p["crv"], "P-256");
        assert_eq!(URL_SAFE_NO_PAD.decode(p["x"].as_str().unwrap()).unwrap().len(), 32);
        assert_ne!(DeviceIdentity::from_saved("", "").id, d.id);
    }

    #[test]
    fn signature_is_valid_and_has_right_layout() {
        let d = DeviceIdentity::generate();
        let sk = d.key().unwrap();
        let body = br#"{"a":1}"#;
        let ts = 133_000_000_000_000_000i64;
        let header = STANDARD.decode(signature_header(&sk, ts, "POST", "/authorize", body)).unwrap();
        assert_eq!(header.len(), 4 + 8 + 64);
        assert_eq!(&header[..4], &1i32.to_be_bytes());
        assert_eq!(&header[4..12], &ts.to_be_bytes());
        let sig = Signature::from_slice(&header[12..]).unwrap();
        sk.verifying_key().verify(&signature_content(ts, "POST", "/authorize", "", body), &sig).unwrap();
        let c = signature_content(ts, "POST", "/p", "", b"x");
        assert_eq!(c.len(), 4 + 1 + 8 + 1 + 4 + 1 + 2 + 1 + 0 + 1 + 1 + 1);
    }

    #[test]
    fn parses_xbox_and_profile() {
        let x: XblToken = serde_json::from_str(r#"{"IssueInstant":"x","Token":"tok","DisplayClaims":{"xui":[{"uhs":"123"}]}}"#).unwrap();
        assert_eq!(xbl_header(&x).unwrap(), "XBL3.0 x=123;tok");
        let p: McProfile = serde_json::from_str(r#"{"id":"abc","name":"Steve","skins":[{"id":"1","state":"ACTIVE","url":"http://s","variant":"CLASSIC"}]}"#).unwrap();
        assert_eq!(p.skins[0].url, "http://s");
        let d: DeviceCode = serde_json::from_str(r#"{"user_code":"AB12","device_code":"dc","verification_uri":"https://microsoft.com/link"}"#).unwrap();
        assert_eq!((d.interval, d.expires_in), (5, 900));
        assert!(xerr_message(2148916233).contains("Xbox"));
    }
}
