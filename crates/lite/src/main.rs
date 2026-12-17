#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod blocks;
mod frame;
mod ico;
mod mascot;
mod mascot_data;
mod pages;
mod skin;
mod skin3d;
mod style;

use eframe::egui::{self, TextureHandle, TextureOptions};
use kbok_core::{
    config::{AccountEntry, AccountKind, Config, MsCape, PlayerEntry, SkinEntry}, skinserver::{self, KnownPlayer, SkinState}, dirs::Dirs, download::Progress, install, java, launch,
    loaders::{self, Loader, Profile}, manifest::{self, VersionEntry}, msauth, play,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const TG: &str = "https://t.me/KBAKEH";

#[derive(Clone, PartialEq)]
pub enum State { Idle, Busy, Running, Error(String) }

#[derive(Clone, Copy, PartialEq)]
pub enum Page { Play, Skins, Accounts, Settings }

#[derive(Clone, Copy, PartialEq)]
pub enum SkinsTab { Mine, Players }

#[derive(Clone, Copy, PartialEq)]
pub enum Tab { Builds, Release, Snapshot, Beta, Alpha }

impl Tab {
    pub fn matches(self, kind: &str) -> bool {
        match self {
            Tab::Builds => false,
            Tab::Release => kind == "release" || kind == "custom",
            Tab::Snapshot => kind == "snapshot",
            Tab::Beta => kind == "old_beta",
            Tab::Alpha => kind == "old_alpha",
        }
    }
}

#[derive(Clone)]
pub enum LoaderInfo { Loading, Ver(String), Unsupported, Err(String) }

#[derive(Clone)]
pub enum MsFlow { Idle, Starting, Code(msauth::DeviceCode), Error(String) }

pub struct Shared {
    pub versions: Arc<Vec<VersionEntry>>,
    pub installed: Arc<HashSet<String>>,
    pub profiles: Arc<Vec<Profile>>,
    pub state: State,
    pub log: Vec<String>,
    pub running_since: Option<Instant>,
    pub javas: Option<Vec<java::JavaInstall>>,
    pub picked_skin: Option<PathBuf>,
    pub picked_icon: Option<PathBuf>,
    pub picked_cape: Option<PathBuf>,
    pub loader_info: HashMap<(String, Loader), LoaderInfo>,
    pub ms: MsFlow,
    pub new_ms: Option<(msauth::McSession, Option<String>, Option<String>)>,
    /// обновление плащей Microsoft: (аккаунт с токенами, плащи, файл активного плаща)
    pub cape_update: Option<(AccountEntry, Vec<MsCape>, Option<String>)>,
    pub skin_active: bool,
    pub learned: Vec<String>,
    pub refreshed: Option<AccountEntry>,
    pub java_status: Option<String>,
}

pub enum Act {
    Play, OpenFolder, ShortcutCreate, PickSkin, AddSkinPath(String), DeleteSkin(usize), AssignSkin(Option<String>),
    RefreshJava, OpenRoot, AddOffline(String), DeleteAccount(usize), SelectAccount(usize), MsLogin, MsCancel,
    DeleteVersion(String, bool), PickIcon, InstallJava,
    PickCape, AddCapePath(String), DeleteCape(usize), AssignCape(Option<String>), SetSlim(bool), MsCape(Option<Option<String>>),
    PlayerAdd(String), PlayerRemove(usize), PlayerSkin(usize, Option<String>), PlayerCape(usize, Option<String>), CreateInstance(String), DeleteInstance(String, bool),
}

pub struct App {
    pub rt: tokio::runtime::Runtime,
    pub dirs: Dirs,
    pub client: kbok_core::reqwest::Client,
    pub cfg: Config,
    pub shared: Arc<Mutex<Shared>>,
    pub progress: Arc<Progress>,
    pub icons: style::Icons,
    pub page: Page,
    pub tab: Tab,
    pub search: String,
    /// (id, удалить данные, подпись, это сборка?)
    pub confirm_delete: Option<(String, bool, String, bool)>,
    pub new_build_open: bool,
    pub new_build_name: String,
    pub shortcut_open: bool,
    pub shortcut_icon: String,
    pub skin_path_input: String,
    pub offline_input: String,
    pub tex_cache: HashMap<String, TextureHandle>,
    pub skin_tex: Option<(String, TextureHandle)>,
    pub avatar: Option<(String, TextureHandle)>,
    pub note: String,
    pub mini: bool,
    pub ms_task: Option<tokio::task::JoinHandle<()>>,
    pub closing: bool,
    pub mascot: mascot::Mascot,
    pub mascot_parts: Option<mascot::Parts>,
    pub skin_state: Arc<SkinState>,
    pub viewer: skin3d::Viewer,
    pub tex3d: HashMap<String, (TextureHandle, [usize; 2])>,
    pub skins_tab: SkinsTab,
    pub player_sel: Option<usize>,
    pub player_input: String,
    pub cape_path_input: String,
}

pub fn friendly(e: &str) -> String {
    let l = e.to_lowercase();
    if l.contains("dns") || l.contains("error sending request") || l.contains("connect") {
        return "Нет подключения к интернету или сервер недоступен".into();
    }
    e.chars().take(160).collect()
}

pub fn refresh_installed(dirs: &Dirs, sh: &Arc<Mutex<Shared>>) {
    let (set, profiles) = (install::installed_versions(dirs), loaders::list_profiles(dirs));
    let mut s = sh.lock().unwrap();
    s.installed = Arc::new(set);
    s.profiles = Arc::new(profiles);
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, autoplay: Option<(String, String, Option<String>)>) -> Self {
        style::install(&cc.egui_ctx);
        let icons = style::load_icons(&cc.egui_ctx);
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let dirs = Dirs::resolve();
        let client = kbok_core::http_client();
        let shared = Arc::new(Mutex::new(Shared {
            versions: Arc::new(vec![]), installed: Arc::new(install::installed_versions(&dirs)),
            profiles: Arc::new(loaders::list_profiles(&dirs)), state: State::Idle, log: vec![], running_since: None,
            javas: None, picked_skin: None, picked_icon: None, picked_cape: None, loader_info: HashMap::new(), ms: MsFlow::Idle,
            new_ms: None, refreshed: None, java_status: None, cape_update: None, skin_active: false, learned: vec![],
        }));
        {
            let (c, sh, ctx) = (client.clone(), shared.clone(), cc.egui_ctx.clone());
            rt.spawn(async move {
                match manifest::fetch_manifest(&c).await {
                    Ok(m) => sh.lock().unwrap().versions = Arc::new(m.versions),
                    Err(e) => sh.lock().unwrap().state = State::Error(friendly(&e.to_string())),
                }
                ctx.request_repaint();
            });
        }
        let mut cfg = Config::load(&dirs);
        let mini = autoplay.is_some();
        if let Some((mc, loader, inst)) = autoplay {
            cfg.last_version = Some(mc); cfg.loader = loader; cfg.selected_instance = None;
            if let Some(i) = inst.and_then(|id| cfg.instances.iter().find(|e| e.id == id).cloned()) {
                cfg.last_version = Some(i.mc); cfg.loader = i.loader; cfg.selected_instance = Some(i.id);
            }
        }
        let start_tab = if cfg.instances.is_empty() { Tab::Release } else { Tab::Builds };
        let mut app = Self {
            rt, dirs, client, cfg, shared, progress: Arc::new(Progress::default()), icons, page: Page::Play, tab: start_tab,
            search: String::new(), confirm_delete: None, new_build_open: false, new_build_name: String::new(), shortcut_open: false, shortcut_icon: String::new(),
            skin_path_input: String::new(), offline_input: String::new(), tex_cache: HashMap::new(), skin_tex: None,
            avatar: None, note: String::new(), mini, ms_task: None, closing: false, mascot: mascot::Mascot::new(), mascot_parts: None,
            skin_state: SkinState::new(kbok_core::http_client(), true, true), viewer: skin3d::Viewer::default(), tex3d: HashMap::new(),
            skins_tab: SkinsTab::Mine, player_sel: None, player_input: String::new(), cape_path_input: String::new(),
        };
        if mini { app.start_play(&cc.egui_ctx); }
        app
    }

    pub fn loader(&self) -> Loader { Loader::from_key(&self.cfg.loader) }

    /// Ключ сборки «версия|загрузчик» — по нему хранится иконка.
    pub fn sel_key(&self) -> Option<String> {
        if let Some(i) = &self.cfg.selected_instance { return Some(format!("inst:{i}")); }
        self.cfg.last_version.as_ref().map(|v| format!("{v}|{}", self.cfg.loader))
    }

    pub fn selected_build(&self) -> Option<&kbok_core::config::InstanceEntry> {
        let id = self.cfg.selected_instance.as_ref()?;
        self.cfg.instances.iter().find(|i| &i.id == id)
    }

    /// id установленного профиля (или ванильной версии) для выбранной сборки.
    pub fn profile_id(&self, profiles: &[Profile]) -> Option<String> {
        let mc = self.cfg.last_version.clone()?;
        match self.loader() {
            Loader::Vanilla => Some(mc),
            l => profiles.iter().find(|p| p.mc == mc && p.loader == l).map(|p| p.id.clone()),
        }
    }

    pub fn block_tex(&mut self, ctx: &egui::Context, key: &str) -> TextureHandle {
        if let Some(t) = self.tex_cache.get(key) { return t.clone(); }
        let bytes: Vec<u8> = blocks::find(key).map(|b| b.to_vec())
            .or_else(|| std::fs::read(key).ok())
            .unwrap_or_else(|| blocks::find("grass").unwrap().to_vec());
        let img = image::load_from_memory(&bytes).map(|i| i.to_rgba8())
            .unwrap_or_else(|_| image::RgbaImage::new(1, 1));
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
        let t = ctx.load_texture(format!("blk-{key}"), ci, TextureOptions::NEAREST);
        self.tex_cache.insert(key.to_string(), t.clone());
        t
    }

    pub fn default_icon_name(loader: Loader) -> &'static str {
        match loader { Loader::Vanilla => "grass", Loader::Fabric => "planks", Loader::Quilt => "amethyst", Loader::Forge => "furnace", Loader::NeoForge => "magma" }
    }

    pub fn icon_name(&self) -> String {
        self.sel_key().and_then(|k| self.cfg.icons.get(&k).cloned()).unwrap_or_else(|| Self::default_icon_name(self.loader()).into())
    }

    fn skin_bytes(&self, file: Option<&str>) -> Vec<u8> {
        file.and_then(|f| std::fs::read(self.dirs.skins().join(f)).ok()).unwrap_or_else(|| skin::DEFAULT_SKIN.to_vec())
    }

    pub fn skin_texture(&mut self, ctx: &egui::Context, file: Option<&str>) -> TextureHandle {
        let key = file.unwrap_or_default().to_string();
        if let Some((k, t)) = &self.skin_tex { if *k == key { return t.clone(); } }
        let b = self.skin_bytes(file);
        let img = skin::front_preview(&b).or_else(|| skin::front_preview(skin::DEFAULT_SKIN)).unwrap();
        let t = ctx.load_texture("skin", img, TextureOptions::NEAREST);
        self.skin_tex = Some((key, t.clone()));
        t
    }

    /// Все, кого сервер скинов умеет одевать: свои офлайн-аккаунты и добавленные игроки.
    pub fn known_players(&self) -> Vec<KnownPlayer> {
        let (skins, capes) = (self.dirs.skins(), self.dirs.capes());
        let slim_of = |f: &Option<String>| f.as_ref().and_then(|f| self.cfg.skins.iter().find(|s| &s.file == f)).map(|s| s.slim).unwrap_or(false);
        let mut out = Vec::new();
        for a in self.cfg.accounts.iter().filter(|a| a.kind == AccountKind::Offline) {
            out.push(KnownPlayer { name: a.name.clone(), skin: skinserver::file_in(&skins, &a.skin), slim: slim_of(&a.skin), cape: skinserver::file_in(&capes, &a.cape) });
        }
        for p in &self.cfg.players {
            out.push(KnownPlayer { name: p.name.clone(), skin: skinserver::file_in(&skins, &p.skin), slim: slim_of(&p.skin), cape: skinserver::file_in(&capes, &p.cape) });
        }
        out
    }

    fn load_tex3d(&mut self, ctx: &egui::Context, key: String, bytes: Option<Vec<u8>>) -> Option<(TextureHandle, [usize; 2])> {
        if let Some(t) = self.tex3d.get(&key) { return Some(t.clone()); }
        let img = image::load_from_memory(&bytes?).ok()?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        let t = ctx.load_texture(format!("3d-{key}"), egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), TextureOptions::NEAREST);
        self.tex3d.insert(key, (t.clone(), size));
        Some((t, size))
    }

    /// Текстура скина для 3D (если файла нет — стандартный Стив).
    pub fn skin_tex3d(&mut self, ctx: &egui::Context, file: Option<&str>) -> (TextureHandle, [usize; 2]) {
        let bytes = file.and_then(|f| std::fs::read(self.dirs.skins().join(f)).ok());
        let key = format!("s:{}", if bytes.is_some() { file.unwrap_or("") } else { "" });
        self.load_tex3d(ctx, key, Some(bytes.unwrap_or_else(|| skin::DEFAULT_SKIN.to_vec()))).expect("default skin")
    }

    pub fn cape_tex3d(&mut self, ctx: &egui::Context, file: Option<&str>) -> Option<(TextureHandle, [usize; 2])> {
        let f = file?;
        let bytes = std::fs::read(self.dirs.capes().join(f)).ok()?;
        self.load_tex3d(ctx, format!("c:{f}"), Some(bytes))
    }

    pub fn avatar_texture(&mut self, ctx: &egui::Context) -> TextureHandle {
        let file = self.cfg.account().skin.clone();
        let key = format!("{}|{}", self.cfg.account().uuid, file.clone().unwrap_or_default());
        if let Some((k, t)) = &self.avatar { if *k == key { return t.clone(); } }
        let b = self.skin_bytes(file.as_deref());
        let img = skin::head(&b).or_else(|| skin::head(skin::DEFAULT_SKIN)).unwrap();
        let t = ctx.load_texture("avatar", img, TextureOptions::NEAREST);
        self.avatar = Some((key, t.clone()));
        t
    }

    pub fn start_play(&mut self, ctx: &egui::Context) {
        let Some(mc) = self.cfg.last_version.clone() else { return };
        self.cfg.save(&self.dirs);
        self.progress = Arc::new(Progress::default());
        {
            let mut s = self.shared.lock().unwrap();
            s.state = State::Busy; s.log.clear(); s.running_since = None;
        }
        let want_skins = self.cfg.offline_skins && self.cfg.account().kind == AccountKind::Offline;
        let known = if want_skins { self.known_players() } else { vec![] };
        let skin_state = self.skin_state.clone();
        skin_state.use_ely.store(self.cfg.skin_ely, std::sync::atomic::Ordering::Relaxed);
        skin_state.use_mojang.store(self.cfg.skin_mojang, std::sync::atomic::Ordering::Relaxed);
        let mut req = play::PlayRequest {
            mc, loader: self.loader(), account: self.cfg.account().clone(), ram_mb: self.cfg.ram_mb,
            java_override: self.cfg.java_path.clone(), ms_client_id: self.cfg.ms_client_id.clone(),
            instance_dir: self.cfg.selected_instance.clone(), extra_jvm: vec![],
        };
        let (dirs, c, sh, pr, ctx) = (self.dirs.clone(), self.client.clone(), self.shared.clone(), self.progress.clone(), ctx.clone());
        self.rt.spawn(async move {
            sh.lock().unwrap().skin_active = false;
            if want_skins {
                // Офлайн-скины: локальный Yggdrasil-сервер + агент authlib-injector
                pr.set_stage("Офлайн-скины");
                skin_state.set_players(known);
                let prep: kbok_core::Result<(u16, std::path::PathBuf)> = async {
                    let port = skinserver::start(skin_state.clone()).await?;
                    let jar = skinserver::ensure_injector(&c, &dirs).await?;
                    Ok((port, jar))
                }.await;
                match prep {
                    Ok((port, jar)) => {
                        req.extra_jvm.push(format!("-javaagent:{}=http://127.0.0.1:{port}", jar.display()));
                        req.extra_jvm.push("-Dauthlibinjector.noLogFile".into());
                        sh.lock().unwrap().skin_active = true;
                    }
                    Err(e) => sh.lock().unwrap().log.push(format!("Офлайн-скины недоступны: {e}")),
                }
            }
            let res = play::play(&c, &dirs, req, pr).await;
            refresh_installed(&dirs, &sh);
            match res {
                Ok(mut st) => {
                    { let mut s = sh.lock().unwrap(); s.refreshed = Some(st.account.clone()); s.state = State::Running; s.running_since = Some(Instant::now()); }
                    let code = loop {
                        tokio::time::sleep(Duration::from_millis(400)).await;
                        let lines = launch::tail_log(&st.game.log_path, 80);
                        if want_skins {
                            // ники, замеченные в игре, добавляем в словарь сервера скинов
                            for l in &lines {
                                if let Some(n) = skinserver::name_from_log_line(l) {
                                    if skin_state.learn_name(&n) { sh.lock().unwrap().learned.push(n); }
                                }
                            }
                        }
                        sh.lock().unwrap().log = lines.iter().rev().take(14).rev().cloned().collect();
                        ctx.request_repaint();
                        match st.game.child.try_wait() { Ok(Some(status)) => break status.code().unwrap_or(-1), Ok(None) => {}, Err(_) => break -1 }
                    };
                    let mut s = sh.lock().unwrap();
                    s.state = if code == 0 { State::Idle } else { State::Error(format!("Игра завершилась с кодом {code}")) };
                    s.running_since = None;
                }
                Err(e) => sh.lock().unwrap().state = State::Error(friendly(&e.to_string())),
            }
            ctx.request_repaint();
        });
    }

    pub fn ensure_loader_info(&self, ctx: &egui::Context, mc: &str, loader: Loader) {
        if loader == Loader::Vanilla { return; }
        let key = (mc.to_string(), loader);
        {
            let mut s = self.shared.lock().unwrap();
            if s.loader_info.contains_key(&key) { return; }
            s.loader_info.insert(key.clone(), LoaderInfo::Loading);
        }
        let (c, sh, ctx) = (self.client.clone(), self.shared.clone(), ctx.clone());
        self.rt.spawn(async move {
            let info = match loaders::latest_loader_version(&c, &key.0, loader).await {
                Ok(Some(v)) => LoaderInfo::Ver(v), Ok(None) => LoaderInfo::Unsupported, Err(e) => LoaderInfo::Err(friendly(&e.to_string())),
            };
            sh.lock().unwrap().loader_info.insert(key, info);
            ctx.request_repaint();
        });
    }

    fn start_ms(&mut self, ctx: &egui::Context) {
        let id = msauth::effective_client_id(&self.cfg.ms_client_id);
        self.shared.lock().unwrap().ms = MsFlow::Starting;
        let (c, sh, ctx, dirs) = (self.client.clone(), self.shared.clone(), ctx.clone(), self.dirs.clone());
        self.ms_task = Some(self.rt.spawn(async move {
            let d = match msauth::start_device(&c, &id).await {
                Ok(d) => d,
                Err(e) => { sh.lock().unwrap().ms = MsFlow::Error(e.to_string()); ctx.request_repaint(); return; }
            };
            sh.lock().unwrap().ms = MsFlow::Code(d.clone());
            ctx.request_repaint();
            match msauth::finish_device(&c, &id, &d).await {
                Ok(sess) => {
                    let mut file = None;
                    let mut cape_file = None;
                    if let Some(cp) = sess.capes.iter().find(|x| x.state == "ACTIVE") {
                        if let Ok(b) = kbok_core::download::download_bytes(&c, &cp.url).await {
                            let f = format!("ms-cape-{}.png", cp.id);
                            let _ = std::fs::create_dir_all(dirs.capes());
                            if std::fs::write(dirs.capes().join(&f), b).is_ok() { cape_file = Some(f); }
                        }
                    }
                    if let Some(url) = &sess.skin_url {
                        if let Ok(b) = kbok_core::download::download_bytes(&c, url).await {
                            if skin::front_preview(&b).is_some() {
                                let f = format!("ms-{}.png", sess.uuid);
                                let _ = std::fs::create_dir_all(dirs.skins());
                                if std::fs::write(dirs.skins().join(&f), b).is_ok() { file = Some(f); }
                            }
                        }
                    }
                    let mut s = sh.lock().unwrap();
                    s.new_ms = Some((sess, file, cape_file));
                    s.ms = MsFlow::Idle;
                }
                Err(e) => sh.lock().unwrap().ms = MsFlow::Error(e.to_string()),
            }
            ctx.request_repaint();
        }));
    }

    fn apply_new_ms(&mut self, sess: msauth::McSession, skin_file: Option<String>, cape_file: Option<String>) {
        let idx = self.cfg.accounts.iter().position(|a| a.kind == AccountKind::Microsoft && a.uuid == sess.uuid);
        let entry = AccountEntry {
            kind: AccountKind::Microsoft, name: sess.name.clone(), uuid: sess.uuid.clone(), refresh_token: sess.refresh_token,
            mc_token: sess.mc_token, mc_expires: sess.expires_at, ms_client: sess.client_id, dev_key: sess.dev_key, dev_id: sess.dev_id,
            skin: skin_file.clone(), cape: cape_file,
            ms_capes: sess.capes.iter().map(|c| MsCape { id: c.id.clone(), alias: if c.alias.is_empty() { "Плащ".into() } else { c.alias.clone() }, url: c.url.clone(), active: c.state == "ACTIVE" }).collect(),
        };
        let i = match idx { Some(i) => { self.cfg.accounts[i] = entry; i } None => { self.cfg.accounts.push(entry); self.cfg.accounts.len() - 1 } };
        self.cfg.selected_account = i;
        if let Some(f) = skin_file {
            match self.cfg.skins.iter_mut().find(|s| s.file == f) {
                Some(s) => s.slim = sess.skin_slim,
                None => self.cfg.skins.push(SkinEntry { name: format!("{} (Microsoft)", sess.name), file: f, slim: sess.skin_slim }),
            }
        }
        self.cfg.save(&self.dirs);
        self.note = format!("Вошёл как {}", sess.name);
    }

    pub fn add_skin(&mut self, src: &Path) {
        let result = (|| -> Result<(), String> {
            let bytes = std::fs::read(src).map_err(|e| e.to_string())?;
            if skin::front_preview(&bytes).is_none() { return Err("Нужен PNG-скин 64x64 или 64x32".into()); }
            let name = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Скин".into());
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            let file = format!("skin-{stamp}.png");
            std::fs::create_dir_all(self.dirs.skins()).map_err(|e| e.to_string())?;
            std::fs::write(self.dirs.skins().join(&file), &bytes).map_err(|e| e.to_string())?;
            let slim = image::load_from_memory(&bytes).map(|i| skin3d::is_slim(&i.to_rgba8())).unwrap_or(false);
            self.cfg.skins.push(SkinEntry { name, file: file.clone(), slim });
            self.cfg.account_mut().skin = Some(file);
            Ok(())
        })();
        match result { Ok(()) => { self.cfg.save(&self.dirs); self.note = "Скин добавлен".into(); } Err(e) => self.note = e }
    }

    pub fn add_cape(&mut self, src: &Path) {
        let result = (|| -> Result<(), String> {
            let bytes = std::fs::read(src).map_err(|e| e.to_string())?;
            let (w, h) = image::load_from_memory(&bytes).map(|i| (i.width(), i.height())).map_err(|_| "Это не PNG-картинка".to_string())?;
            if !(w * 17 == h * 22 || w == h * 2) { return Err("Плащ: PNG 64x32 или 22x17".into()); }
            let name = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Плащ".into());
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            let file = format!("cape-{stamp}.png");
            std::fs::create_dir_all(self.dirs.capes()).map_err(|e| e.to_string())?;
            std::fs::write(self.dirs.capes().join(&file), bytes).map_err(|e| e.to_string())?;
            self.cfg.capes.push(SkinEntry { name, file: file.clone(), slim: false });
            self.cfg.account_mut().cape = Some(file);
            Ok(())
        })();
        match result { Ok(()) => { self.cfg.save(&self.dirs); self.note = "Плащ добавлен".into(); } Err(e) => self.note = e }
    }

    /// Плащи Microsoft: обновить список или надеть/снять плащ (None — только обновить).
    fn ms_cape_task(&mut self, ctx: &egui::Context, change: Option<Option<String>>) {
        let acc = self.cfg.account().clone();
        if acc.kind != AccountKind::Microsoft { return; }
        let (c, sh, dirs, ctx, fallback) = (self.client.clone(), self.shared.clone(), self.dirs.clone(), ctx.clone(), self.cfg.ms_client_id.clone());
        self.rt.spawn(async move {
            let res: kbok_core::Result<(AccountEntry, Vec<MsCape>, Option<String>)> = async {
                let a = play::ensure_account(&c, &acc, &fallback).await?;
                if let Some(ch) = &change { msauth::set_active_cape(&c, &a.mc_token, ch.as_deref()).await?; }
                let capes = msauth::fetch_capes(&c, &a.mc_token).await?;
                let mut file = None;
                if let Some(cp) = capes.iter().find(|x| x.state == "ACTIVE") {
                    let f = format!("ms-cape-{}.png", cp.id);
                    if !dirs.capes().join(&f).exists() {
                        let b = kbok_core::download::download_bytes(&c, &cp.url).await?;
                        std::fs::create_dir_all(dirs.capes())?;
                        std::fs::write(dirs.capes().join(&f), b)?;
                    }
                    file = Some(f);
                }
                let list = capes.iter().map(|c| MsCape { id: c.id.clone(), alias: if c.alias.is_empty() { "Плащ".into() } else { c.alias.clone() }, url: c.url.clone(), active: c.state == "ACTIVE" }).collect();
                Ok((a, list, file))
            }.await;
            match res {
                Ok(u) => sh.lock().unwrap().cape_update = Some(u),
                Err(e) => sh.lock().unwrap().log.push(friendly(&e.to_string())),
            }
            ctx.request_repaint();
        });
    }

    pub fn select_build(&mut self, id: &str) {
        if let Some(b) = self.cfg.instances.iter().find(|i| i.id == id).cloned() {
            self.cfg.last_version = Some(b.mc); self.cfg.loader = b.loader; self.cfg.selected_instance = Some(b.id);
            self.note.clear();
        }
    }

    pub fn open_dir(&mut self, p: PathBuf) {
        let _ = std::fs::create_dir_all(&p);
        if open::that(&p).is_err() { self.note = format!("Не удалось открыть {}", p.display()); }
    }

    fn create_shortcut(&mut self) {
        let Some(mc) = self.cfg.last_version.clone() else { return };
        let loader = self.loader();
        let key = format!("{mc}|{}", loader.key());
        let icon_name = self.icon_name();
        let png = blocks::find(&icon_name).map(|b| b.to_vec()).or_else(|| std::fs::read(&icon_name).ok());
        let ico_path = self.dirs.root.join("icons").join(format!("{}.ico", key.replace(['|', ':'], "_")));
        if let Some(ico) = png.as_deref().and_then(ico::png_to_ico) {
            let _ = std::fs::create_dir_all(ico_path.parent().unwrap());
            let _ = std::fs::write(&ico_path, ico);
        }
        #[cfg(windows)]
        if let Ok(exe) = std::env::current_exe() {
            let label = match self.selected_build() {
                Some(b) => format!("Minecraft - {}", b.name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")),
                None if loader == Loader::Vanilla => format!("Minecraft {mc}"),
                None => format!("Minecraft {mc} {}", loader.label()),
            };
            let mut args = if loader == Loader::Vanilla { format!("--play {mc}") } else { format!("--play {mc} --loader {}", loader.key()) };
            if let Some(i) = &self.cfg.selected_instance { args.push_str(&format!(" --instance {i}")); }
            let q = |s: String| s.replace('\'', "''");
            let ps = format!(
                "$d=[Environment]::GetFolderPath('Desktop');$s=(New-Object -COM WScript.Shell).CreateShortcut(\"$d\\{}.lnk\");$s.TargetPath='{}';$s.Arguments='{}';$s.IconLocation='{},0';$s.Save()",
                q(label), q(exe.display().to_string()), q(args), q(ico_path.display().to_string()));
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ps]).creation_flags(0x0800_0000).spawn();
            self.note = "Ярлык создан на рабочем столе".into();
        }
        #[cfg(not(windows))]
        { self.note = format!("Иконка готова: {} (ярлыки — только Windows)", ico_path.display()); }
    }

    fn handle(&mut self, ctx: &egui::Context, act: Act) {
        match act {
            Act::Play => self.start_play(ctx),
            Act::OpenFolder => {
                let profiles = self.shared.lock().unwrap().profiles.clone();
                let id = self.cfg.selected_instance.clone().or_else(|| self.profile_id(&profiles));
                let p = id.map(|i| self.dirs.instances().join(i)).unwrap_or_else(|| self.dirs.instances());
                self.open_dir(p);
            }
            Act::OpenRoot => { let p = self.dirs.root.clone(); self.open_dir(p); }
            Act::ShortcutCreate => { self.create_shortcut(); self.shortcut_open = false; self.cfg.save(&self.dirs); }
            Act::DeleteVersion(id, with_data) => {
                self.confirm_delete = None;
                match install::delete_version(&self.dirs, &id, with_data) {
                    Ok(()) => { refresh_installed(&self.dirs, &self.shared); self.note = format!("{id} удалена"); }
                    Err(e) => self.note = e.to_string(),
                }
            }
            Act::PickSkin => {
                let (sh, c) = (self.shared.clone(), ctx.clone());
                self.rt.spawn_blocking(move || { if let Some(p) = pages::pick_png() { sh.lock().unwrap().picked_skin = Some(p); } c.request_repaint(); });
            }
            Act::PickIcon => {
                let (sh, c) = (self.shared.clone(), ctx.clone());
                self.rt.spawn_blocking(move || { if let Some(p) = pages::pick_png() { sh.lock().unwrap().picked_icon = Some(p); } c.request_repaint(); });
            }
            Act::AddSkinPath(p) => { self.add_skin(Path::new(&p)); self.skin_path_input.clear(); }
            Act::DeleteSkin(i) => {
                if i < self.cfg.skins.len() {
                    let s = self.cfg.skins.remove(i);
                    let _ = std::fs::remove_file(self.dirs.skins().join(&s.file));
                    for a in &mut self.cfg.accounts { if a.skin.as_deref() == Some(s.file.as_str()) { a.skin = None; } }
                    self.cfg.save(&self.dirs);
                }
            }
            Act::AssignSkin(f) => { self.cfg.account_mut().skin = f; self.cfg.save(&self.dirs); }
            Act::RefreshJava => {
                self.shared.lock().unwrap().javas = None;
                let (d, sh, c) = (self.dirs.clone(), self.shared.clone(), ctx.clone());
                self.rt.spawn_blocking(move || { let l = java::detect(&d, true); sh.lock().unwrap().javas = Some(l); c.request_repaint(); });
            }
            Act::AddOffline(name) => {
                let n = name.trim().to_string();
                if !n.is_empty() {
                    self.cfg.accounts.push(AccountEntry::offline(&n));
                    self.cfg.selected_account = self.cfg.accounts.len() - 1;
                    self.cfg.save(&self.dirs);
                    self.offline_input.clear();
                }
            }
            Act::DeleteAccount(i) => {
                if i < self.cfg.accounts.len() {
                    self.cfg.accounts.remove(i);
                    if self.cfg.accounts.is_empty() { self.cfg.accounts.push(AccountEntry::offline("Player")); }
                    self.cfg.selected_account = self.cfg.selected_account.min(self.cfg.accounts.len() - 1);
                    self.cfg.save(&self.dirs);
                }
            }
            Act::SelectAccount(i) => { self.cfg.selected_account = i; self.cfg.save(&self.dirs); }
            Act::InstallJava => {
                let (c, sh, dirs, ctx) = (self.client.clone(), self.shared.clone(), self.dirs.clone(), ctx.clone());
                sh.lock().unwrap().java_status = Some("Узнаю последнюю версию Java…".into());
                self.rt.spawn(async move {
                    let res: kbok_core::Result<u32> = async {
                        let major = java::latest_java_major(&c).await?;
                        sh.lock().unwrap().java_status = Some(format!("Скачиваю Java {major}…"));
                        ctx.request_repaint();
                        java::download_java(&c, &dirs, major).await?;
                        Ok(major)
                    }.await;
                    let d2 = dirs.clone();
                    let list = tokio::task::spawn_blocking(move || java::detect(&d2, true)).await.ok();
                    let mut s = sh.lock().unwrap();
                    if let Some(l) = list { s.javas = Some(l); }
                    s.java_status = Some(match res { Ok(m) => format!("Java {m} установлена. Выбери её в списке ниже"), Err(e) => friendly(&e.to_string()) });
                    ctx.request_repaint();
                });
            }
            Act::CreateInstance(name) => {
                if let Some(mc) = self.cfg.last_version.clone() {
                    let id = kbok_core::config::instance_id(&name, &self.cfg.instances);
                    let name = if name.trim().is_empty() { id.clone() } else { name.trim().to_string() };
                    self.cfg.instances.push(kbok_core::config::InstanceEntry { id: id.clone(), name, mc, loader: self.cfg.loader.clone() });
                    self.cfg.selected_instance = Some(id);
                    self.tab = Tab::Builds;
                    self.new_build_open = false;
                    self.new_build_name.clear();
                    self.cfg.save(&self.dirs);
                    self.note = "Сборка создана".into();
                }
            }
            Act::DeleteInstance(id, with_data) => {
                self.confirm_delete = None;
                self.cfg.instances.retain(|i| i.id != id);
                self.cfg.icons.remove(&format!("inst:{id}"));
                if self.cfg.selected_instance.as_deref() == Some(id.as_str()) { self.cfg.selected_instance = None; }
                if with_data && !id.is_empty() && !id.contains(['/', '\\']) && !id.contains("..") { let _ = std::fs::remove_dir_all(self.dirs.instances().join(&id)); }
                self.cfg.save(&self.dirs);
                self.note = "Сборка удалена".into();
            }
            Act::PickCape => {
                let (sh, c) = (self.shared.clone(), ctx.clone());
                self.rt.spawn_blocking(move || { if let Some(p) = pages::pick_png() { sh.lock().unwrap().picked_cape = Some(p); } c.request_repaint(); });
            }
            Act::AddCapePath(p) => { self.add_cape(Path::new(&p)); self.cape_path_input.clear(); }
            Act::DeleteCape(i) => {
                if i < self.cfg.capes.len() {
                    let c = self.cfg.capes.remove(i);
                    let _ = std::fs::remove_file(self.dirs.capes().join(&c.file));
                    for a in &mut self.cfg.accounts { if a.cape.as_deref() == Some(c.file.as_str()) { a.cape = None; } }
                    for p in &mut self.cfg.players { if p.cape.as_deref() == Some(c.file.as_str()) { p.cape = None; } }
                    self.cfg.save(&self.dirs);
                }
            }
            Act::AssignCape(f) => { self.cfg.account_mut().cape = f; self.cfg.save(&self.dirs); }
            Act::SetSlim(v) => {
                if let Some(f) = self.cfg.account().skin.clone() { if let Some(s) = self.cfg.skins.iter_mut().find(|s| s.file == f) { s.slim = v; } }
                self.cfg.save(&self.dirs);
            }
            Act::MsCape(change) => self.ms_cape_task(ctx, change),
            Act::PlayerAdd(name) => {
                let n = name.trim().to_string();
                let valid = (3..=16).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if !valid { self.note = "Ник: 3–16 символов, латиница, цифры и _".into(); }
                else if self.cfg.players.iter().any(|p| p.name.eq_ignore_ascii_case(&n)) { self.note = "Этот игрок уже в списке".into(); }
                else {
                    self.cfg.players.push(PlayerEntry { name: n, skin: None, cape: None, auto: false });
                    self.player_sel = Some(self.cfg.players.len() - 1);
                    self.player_input.clear();
                    self.cfg.save(&self.dirs);
                }
            }
            Act::PlayerRemove(i) => {
                if i < self.cfg.players.len() { self.cfg.players.remove(i); self.player_sel = None; self.cfg.save(&self.dirs); }
            }
            Act::PlayerSkin(i, f) => { if let Some(p) = self.cfg.players.get_mut(i) { p.skin = f; p.auto = false; } self.cfg.save(&self.dirs); }
            Act::PlayerCape(i, f) => { if let Some(p) = self.cfg.players.get_mut(i) { p.cape = f; p.auto = false; } self.cfg.save(&self.dirs); }
            Act::MsLogin => self.start_ms(ctx),
            Act::MsCancel => {
                if let Some(t) = self.ms_task.take() { t.abort(); }
                self.shared.lock().unwrap().ms = MsFlow::Idle;
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        style::paint_bg(ctx);

        // Забираем результаты фоновых задач
        let (picked_skin, picked_icon, picked_cape, new_ms, refreshed, cape_update, learned) = {
            let mut s = self.shared.lock().unwrap();
            (s.picked_skin.take(), s.picked_icon.take(), s.picked_cape.take(), s.new_ms.take(), s.refreshed.take(), s.cape_update.take(), std::mem::take(&mut s.learned))
        };
        for n in learned {
            let known = self.cfg.players.iter().any(|p| p.name.eq_ignore_ascii_case(&n)) || self.cfg.accounts.iter().any(|a| a.name.eq_ignore_ascii_case(&n));
            if !known && self.cfg.players.iter().filter(|p| p.auto).count() < 300 {
                self.cfg.players.push(PlayerEntry { name: n, skin: None, cape: None, auto: true });
                self.cfg.save(&self.dirs);
            }
        }
        if let Some((a, list, file)) = cape_update {
            if let Some(i) = self.cfg.accounts.iter().position(|x| x.uuid == a.uuid && x.kind == a.kind) {
                self.cfg.accounts[i] = a; self.cfg.accounts[i].ms_capes = list; self.cfg.accounts[i].cape = file;
                self.cfg.save(&self.dirs);
            }
        }
        if let Some(p) = picked_skin { self.add_skin(&p); }
        if let Some(p) = picked_cape { self.add_cape(&p); }
        if let Some(p) = picked_icon {
            if let Some(k) = self.sel_key() { self.cfg.icons.insert(k, p.display().to_string()); self.shortcut_icon = p.display().to_string(); }
        }
        if let Some((s, f, cf)) = new_ms { self.apply_new_ms(s, f, cf); }
        if let Some(a) = refreshed {
            if let Some(i) = self.cfg.accounts.iter().position(|x| x.uuid == a.uuid && x.kind == a.kind) { self.cfg.accounts[i] = a; self.cfg.save(&self.dirs); }
        }

        let snap = pages::Snap::take(self);
        let mut act: Option<Act> = None;

        frame::title_bar(ctx, if self.mini { "KBOKlaunch — запуск игры" } else { "KBOKlaunch Lite" }, &self.block_tex(ctx, "grass"));
        if self.mini {
            self.page_mini(ctx, &snap, &mut act);
        } else {
            self.nav(ctx, &mut act);
            match self.page {
                Page::Play => self.page_play(ctx, &snap, &mut act),
                Page::Skins => self.page_skins(ctx, &mut act),
                Page::Accounts => self.page_accounts(ctx, &snap, &mut act),
                Page::Settings => self.page_settings(ctx, &snap, &mut act),
            }
            self.dialogs(ctx, &snap, &mut act);
        }
        frame::resize_and_outline(ctx);
        if let Some(a) = act { self.handle(ctx, a); }

        // Автозакрытие: игра запущена достаточно давно, чтобы окно открылось
        if let (State::Running, Some(t)) = (&snap.state, snap.running_since) {
            ctx.request_repaint_after(Duration::from_millis(500));
            if (self.mini || self.cfg.close_on_launch) && !self.closing && !snap.skin_active && t.elapsed() > Duration::from_secs(7) {
                self.closing = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) { self.cfg.save(&self.dirs); }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // --play <версия> [--loader fabric|quilt|forge|neoforge]  (так запускает ярлык)
    let play_mc = args.iter().position(|a| a == "--play").and_then(|i| args.get(i + 1).cloned());
    let loader = args.iter().position(|a| a == "--loader").and_then(|i| args.get(i + 1).cloned()).unwrap_or_else(|| "vanilla".into());
    let mini = play_mc.is_some() || args.iter().any(|a| a == "--instance");
    let size = if mini { [640.0, 430.0] } else { [1020.0, 700.0] };
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(size).with_min_inner_size(if mini { [560.0, 380.0] } else { [900.0, 650.0] })
            .with_decorations(false).with_title("KBOKlaunch"),
        ..Default::default()
    };
    let instance = args.iter().position(|a| a == "--instance").and_then(|i| args.get(i + 1).cloned());
    let autoplay = if play_mc.is_some() || instance.is_some() { Some((play_mc.unwrap_or_default(), loader, instance)) } else { None };
    eframe::run_native("KBOKlaunch Lite", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, autoplay)))))
}

