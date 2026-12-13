#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod skin;
mod style;

use eframe::egui::{self, vec2, Align, Align2, Color32, Layout, RichText, Sense, TextureHandle, TextureOptions};
use kbok_core::{
    auth::Account, config::{Config, SkinEntry}, dirs::Dirs, download::Progress, install, java, launch,
    manifest::{self, VersionEntry},
};
use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use style::{button, Kind};

const TG: &str = "https://t.me/KBAKEH";

#[derive(Clone, PartialEq)]
enum State { Idle, Busy, Running, Error(String) }

#[derive(Clone, Copy, PartialEq)]
enum Tab { Release, Snapshot, Beta, Alpha }

impl Tab {
    fn matches(self, kind: &str) -> bool {
        match self {
            Tab::Release => kind == "release" || kind == "custom",
            Tab::Snapshot => kind == "snapshot",
            Tab::Beta => kind == "old_beta",
            Tab::Alpha => kind == "old_alpha",
        }
    }
}

struct Shared {
    versions: Arc<Vec<VersionEntry>>,
    installed: Arc<HashSet<String>>,
    state: State,
    log: VecDeque<String>,
    javas: Option<Vec<java::JavaInstall>>,
    picked_skin: Option<PathBuf>,
}

enum Act {
    Play, OpenFolder, Shortcut, Delete(String, bool), PickSkin, AddSkinPath(String), DeleteSkin, RefreshJava, OpenRoot,
}

struct App {
    rt: tokio::runtime::Runtime,
    dirs: Dirs,
    client: kbok_core::reqwest::Client,
    cfg: Config,
    shared: Arc<Mutex<Shared>>,
    progress: Arc<Progress>,
    icons: style::Icons,
    tab: Tab,
    search: String,
    win_settings: bool,
    win_account: bool,
    win_skins: bool,
    confirm_delete: Option<(String, bool)>,
    skin_path_input: String,
    skin_tex: Option<(String, TextureHandle)>,
    note: String,
    autoplay: Option<String>,
}

fn refresh_installed(dirs: &Dirs, sh: &Arc<Mutex<Shared>>) {
    let set = install::installed_versions(dirs);
    sh.lock().unwrap().installed = Arc::new(set);
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, autoplay: Option<String>) -> Self {
        style::install(&cc.egui_ctx);
        let icons = style::load_icons(&cc.egui_ctx);
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let dirs = Dirs::resolve();
        let client = kbok_core::http_client();
        let shared = Arc::new(Mutex::new(Shared {
            versions: Arc::new(vec![]), installed: Arc::new(install::installed_versions(&dirs)),
            state: State::Idle, log: VecDeque::new(), javas: None, picked_skin: None,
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
        let cfg = Config::load(&dirs);
        Self {
            rt, dirs, client, cfg, shared, progress: Arc::new(Progress::default()), icons, tab: Tab::Release,
            search: String::new(), win_settings: false, win_account: false, win_skins: false, confirm_delete: None,
            skin_path_input: String::new(), skin_tex: None, note: String::new(), autoplay,
        }
    }

    fn play(&mut self, ctx: &egui::Context) {
        let Some(version) = self.cfg.last_version.clone() else { return };
        self.cfg.save(&self.dirs);
        self.progress = Arc::new(Progress::default());
        self.shared.lock().unwrap().log.clear();
        let (dirs, c, sh, pr, ctx, cfg) = (self.dirs.clone(), self.client.clone(), self.shared.clone(), self.progress.clone(), ctx.clone(), self.cfg.clone());
        sh.lock().unwrap().state = State::Busy;
        self.rt.spawn(async move {
            let res: kbok_core::Result<i32> = async {
                let r = install::install_version(&c, &dirs, &version, pr.clone()).await?;
                refresh_installed(&dirs, &sh);
                ctx.request_repaint();
                let need = r.java_major.unwrap_or(8);
                pr.set_stage("Поиск Java");
                let d2 = dirs.clone();
                let found = match cfg.java_path.clone() {
                    Some(j) => Some(j),
                    None => tokio::task::spawn_blocking(move || java::find_java(&d2, need)).await.ok().flatten(),
                };
                let j = match found {
                    Some(j) => j,
                    None => { pr.set_stage(&format!("Скачиваю Java {need}")); java::download_java(&c, &dirs, need).await? }
                };
                let o = launch::LaunchOpts {
                    java: j, game_dir: dirs.instances().join(&version), account: Account::offline(&cfg.username),
                    ram_mb: cfg.ram_mb, extra_jvm: vec![], window: None,
                };
                let mut g = launch::launch(&dirs, &r, &o).await?;
                sh.lock().unwrap().state = State::Running;
                ctx.request_repaint();
                while let Some(l) = g.logs.recv().await {
                    let mut s = sh.lock().unwrap();
                    if s.log.len() >= 300 { s.log.pop_front(); }
                    s.log.push_back(l.text);
                    drop(s);
                    ctx.request_repaint();
                }
                Ok(g.child.wait().await?.code().unwrap_or(-1))
            }.await;
            sh.lock().unwrap().state = match res {
                Ok(0) => State::Idle,
                Ok(code) => State::Error(format!("Игра завершилась с кодом {code}")),
                Err(e) => State::Error(friendly(&e.to_string())),
            };
            ctx.request_repaint();
        });
    }

    fn make_shortcut(&mut self) {
        #[cfg(windows)]
        if let (Ok(exe), Some(v)) = (std::env::current_exe(), &self.cfg.last_version) {
            let ps = format!(
                "$d=[Environment]::GetFolderPath('Desktop');$s=(New-Object -COM WScript.Shell).CreateShortcut(\"$d\\Minecraft {v}.lnk\");$s.TargetPath='{}';$s.Arguments='--play {v}';$s.Save()",
                exe.display());
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ps]).creation_flags(0x0800_0000).spawn();
            self.note = "Ярлык создан на рабочем столе".into();
        }
        #[cfg(not(windows))]
        { self.note = "Ярлыки пока только для Windows".into(); }
    }

    fn open_dir(&mut self, p: PathBuf) {
        let _ = std::fs::create_dir_all(&p);
        if open::that(&p).is_err() { self.note = format!("Не удалось открыть {}", p.display()); }
    }

    fn add_skin(&mut self, src: &Path) {
        let result = (|| -> Result<(), String> {
            let bytes = std::fs::read(src).map_err(|e| e.to_string())?;
            if skin::front_preview(&bytes).is_none() { return Err("Нужен PNG-скин 64x64 или 64x32".into()); }
            let name = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Скин".into());
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
            let file = format!("skin-{stamp}.png");
            std::fs::create_dir_all(self.dirs.skins()).map_err(|e| e.to_string())?;
            std::fs::write(self.dirs.skins().join(&file), bytes).map_err(|e| e.to_string())?;
            self.cfg.skins.push(SkinEntry { name, file });
            self.cfg.selected_skin = Some(self.cfg.skins.len() - 1);
            Ok(())
        })();
        match result {
            Ok(()) => { self.cfg.save(&self.dirs); self.note = "Скин добавлен".into(); }
            Err(e) => self.note = e,
        }
    }

    fn delete_skin(&mut self) {
        if let Some(i) = self.cfg.selected_skin.filter(|i| *i < self.cfg.skins.len()) {
            let s = self.cfg.skins.remove(i);
            let _ = std::fs::remove_file(self.dirs.skins().join(s.file));
            self.cfg.selected_skin = if self.cfg.skins.is_empty() { None } else { Some(i.saturating_sub(1)) };
            self.cfg.save(&self.dirs);
        }
    }

    fn skin_texture(&mut self, ctx: &egui::Context) -> TextureHandle {
        let key = self.cfg.selected_skin.and_then(|i| self.cfg.skins.get(i)).map(|s| s.file.clone()).unwrap_or_default();
        if let Some((k, t)) = &self.skin_tex { if *k == key { return t.clone(); } }
        let bytes = if key.is_empty() { skin::DEFAULT_SKIN.to_vec() } else { std::fs::read(self.dirs.skins().join(&key)).unwrap_or_else(|_| skin::DEFAULT_SKIN.to_vec()) };
        let img = skin::front_preview(&bytes).or_else(|| skin::front_preview(skin::DEFAULT_SKIN)).unwrap();
        let t = ctx.load_texture("skin", img, TextureOptions::NEAREST);
        self.skin_tex = Some((key, t.clone()));
        t
    }
}

fn friendly(e: &str) -> String {
    let l = e.to_lowercase();
    if l.contains("dns") || l.contains("error sending request") || l.contains("connect") {
        return "Нет подключения к интернету или сервер недоступен".into();
    }
    e.chars().take(140).collect()
}

fn kind_label(k: &str) -> &'static str {
    match k { "release" => "Релиз", "snapshot" => "Снапшот", "old_beta" => "Beta", "old_alpha" => "Alpha", _ => "Своя" }
}

fn pick_png() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8;Add-Type -AssemblyName System.Windows.Forms;$d=New-Object System.Windows.Forms.OpenFileDialog;$d.Filter='PNG|*.png';if($d.ShowDialog() -eq 'OK'){$d.FileName}";
        let out = std::process::Command::new("powershell").args(["-NoProfile", "-STA", "-Command", script]).creation_flags(0x0800_0000).output().ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        return if s.is_empty() { None } else { Some(s.into()) };
    }
    #[allow(unreachable_code)]
    None
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        style::paint_bg(ctx);
        let icons = self.icons.clone();
        let (state, versions, installed, log, picked) = {
            let mut s = self.shared.lock().unwrap();
            (s.state.clone(), s.versions.clone(), s.installed.clone(), s.log.iter().rev().take(5).cloned().collect::<Vec<_>>(), s.picked_skin.take())
        };
        if let Some(p) = picked { self.add_skin(&p); }
        if let Some(v) = self.autoplay.take() { self.cfg.last_version = Some(v); self.play(ctx); }
        let busy = state == State::Busy || state == State::Running;
        let mut act: Option<Act> = None;
        let sel = self.cfg.last_version.clone();
        let sel_installed = sel.as_ref().map(|v| installed.contains(v)).unwrap_or(false);

        // Верх: логотип и аккаунт
        egui::TopBottomPanel::top("top").show_separator_line(false).frame(egui::Frame::none().inner_margin(egui::Margin::symmetric(18.0, 12.0))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::Image::new(&icons.logo).fit_to_exact_size(vec2(300.0, 300.0 * 203.0 / 720.0)));
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    let nick: String = self.cfg.username.chars().take(12).collect();
                    if button(ui, &nick, Some(&icons.steve), Kind::Gray, vec2(210.0, 44.0), true).clicked() { self.win_account = true; }
                });
            });
        });

        // Право: действия
        egui::SidePanel::right("actions").exact_width(272.0).resizable(false).show_separator_line(false)
            .frame(egui::Frame::none().inner_margin(egui::Margin { left: 0.0, right: 18.0, top: 0.0, bottom: 18.0 })).show(ctx, |ui| {
            style::panel(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(sel.clone().unwrap_or_else(|| "Версия не выбрана".into())).heading());
                ui.horizontal(|ui| {
                    if sel_installed {
                        ui.add(egui::Image::new(&icons.check).fit_to_exact_size(vec2(18.0, 18.0)));
                        ui.label("Установлена");
                    } else if sel.is_some() {
                        ui.label(RichText::new("Скачается при запуске").color(style::MUTED));
                    }
                });
                if let State::Error(e) = &state { ui.label(RichText::new(e).size(12.0).color(style::ERR)); }
                else if !self.note.is_empty() { ui.label(RichText::new(&self.note).size(12.0).color(style::MUTED)); }
            });
            let w = ui.available_width();
            ui.add_enabled_ui(sel.is_some() && !busy, |ui| {
                if button(ui, "Папка игры", Some(&icons.folder), Kind::Gray, vec2(w, 44.0), true).clicked() { act = Some(Act::OpenFolder); }
                if button(ui, "Ярлык", Some(&icons.shortcut), Kind::Gray, vec2(w, 44.0), true).clicked() { act = Some(Act::Shortcut); }
            });
            if button(ui, "Удалить", Some(&icons.trash), Kind::Red, vec2(w, 44.0), sel_installed && !busy).clicked() {
                if let Some(v) = &sel { self.confirm_delete = Some((v.clone(), false)); }
            }
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                if button(ui, "Telegram-канал", Some(&icons.telegram), Kind::Blue, vec2(w, 44.0), true).clicked() { let _ = open::that(TG); }
                ui.allocate_ui_with_layout(vec2(w, 44.0), Layout::left_to_right(Align::Center), |ui| {
                    let half = (w - 8.0) / 2.0;
                    if button(ui, "Настройки", Some(&icons.gear), Kind::Gray, vec2(half, 44.0), true).clicked() { self.win_settings = true; }
                    if button(ui, "Скины", Some(&icons.steve), Kind::Gray, vec2(half, 44.0), true).clicked() { self.win_skins = true; }
                });
                button(ui, "Мультиплеер", Some(&icons.multiplayer), Kind::Gray, vec2(w, 44.0), false).on_disabled_hover_text("Скоро: P2P-сеть как Hamachi");
                match &state {
                    State::Busy => {
                        let st = self.progress.stage.lock().unwrap().clone();
                        style::progress(ui, self.progress.fraction(), &st, 64.0);
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    }
                    State::Running => { style::progress(ui, 1.0, "Игра запущена", 64.0); }
                    _ => {
                        let can = sel.is_some() && !self.cfg.username.trim().is_empty();
                        if button(ui, "ИГРАТЬ", None, Kind::Green, vec2(w, 72.0), can).clicked() { act = Some(Act::Play); }
                    }
                }
            });
        });

        // Центр: список версий
        egui::CentralPanel::default().frame(egui::Frame::none().inner_margin(egui::Margin { left: 18.0, right: 12.0, top: 0.0, bottom: 18.0 })).show(ctx, |ui| {
            style::panel(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    let bw = (ui.available_width() - 3.0 * 8.0) / 4.0;
                    for (t, name) in [(Tab::Release, "Релизы"), (Tab::Snapshot, "Снапшоты"), (Tab::Beta, "Beta"), (Tab::Alpha, "Alpha")] {
                        if button(ui, name, None, if self.tab == t { Kind::Green } else { Kind::Gray }, vec2(bw, 34.0), true).clicked() { self.tab = t; }
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Поиск версии…").desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));

                // Установленные версии — наверх. Свои профили (Fabric и др.), которых нет в манифесте, добавляем сами.
                let q = self.search.to_lowercase();
                let mut rows: Vec<(String, String, bool)> = versions.iter()
                    .filter(|v| self.tab.matches(&v.kind) && (q.is_empty() || v.id.to_lowercase().contains(&q)))
                    .map(|v| (v.id.clone(), v.kind.clone(), installed.contains(&v.id))).collect();
                if self.tab == Tab::Release {
                    for id in installed.iter() {
                        if !versions.iter().any(|v| &v.id == id) && (q.is_empty() || id.to_lowercase().contains(&q)) {
                            rows.push((id.clone(), "custom".into(), true));
                        }
                    }
                }
                // Установленные наверх; внутри группы — по номеру версии, новые выше.
                let key = |id: &str| -> Vec<u32> { id.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect() };
                rows.sort_by(|a, b| (!a.2).cmp(&!b.2).then_with(|| if a.1 == "custom" && b.1 == "custom" { key(&b.0).cmp(&key(&a.0)) } else { std::cmp::Ordering::Equal }));
                if versions.is_empty() && !matches!(state, State::Error(_)) { ui.label(RichText::new("Загружаю список версий…").color(style::MUTED)); }

                let log_h = if log.is_empty() { 0.0 } else { 92.0 };
                egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(ui.available_height() - log_h)
                    .show_rows(ui, 38.0, rows.len(), |ui, range| {
                        for i in range {
                            let (id, kind, inst) = &rows[i];
                            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                            let selected = sel.as_deref() == Some(id.as_str());
                            let bg = if selected { style::ROW_SEL } else if resp.hovered() { style::ROW_HOVER } else { style::ROW };
                            let p = ui.painter();
                            p.rect_filled(rect, 0.0, style::OUT);
                            p.rect_filled(rect.shrink(2.0), 0.0, bg);
                            if *inst {
                                p.image(icons.check.id(), egui::Rect::from_center_size(egui::pos2(rect.left() + 20.0, rect.center().y), vec2(20.0, 20.0)),
                                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                            }
                            p.text(egui::pos2(rect.left() + 38.0, rect.center().y), Align2::LEFT_CENTER, id, egui::FontId::proportional(15.0), style::TEXT);
                            p.text(egui::pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, kind_label(kind), egui::FontId::proportional(12.0), style::MUTED);
                            if resp.clicked() { self.cfg.last_version = Some(id.clone()); self.note.clear(); }
                            if resp.double_clicked() && !busy { self.cfg.last_version = Some(id.clone()); act = Some(Act::Play); }
                        }
                    });
                if !log.is_empty() {
                    egui::Frame::none().fill(style::OUT).inner_margin(6.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for l in log.iter().rev() { ui.label(RichText::new(l).monospace().size(11.0).color(style::MUTED)); }
                    });
                }
            });
        });

        // ——— Окна ———
        if self.win_account {
            egui::Window::new("acc").title_bar(false).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(style::window_frame()).show(ctx, |ui| {
                ui.set_width(380.0);
                if style::window_header(ui, "Аккаунт", &icons.cross) { self.win_account = false; self.cfg.save(&self.dirs); }
                ui.label("Офлайн-ник");
                ui.add(egui::TextEdit::singleline(&mut self.cfg.username).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
                button(ui, "Войти через Microsoft", Some(&icons.steve), Kind::Gray, vec2(ui.available_width(), 44.0), false).on_disabled_hover_text("Скоро");
                ui.label(RichText::new("Офлайн-режим работает на любых серверах без проверки лицензии.").size(12.0).color(style::MUTED));
            });
        }
        if self.win_settings {
            let javas = {
                let s = self.shared.lock().unwrap();
                if s.javas.is_none() {
                    let (d, sh, c) = (self.dirs.clone(), self.shared.clone(), ctx.clone());
                    self.rt.spawn_blocking(move || { let l = java::detect(&d, false); sh.lock().unwrap().javas = Some(l); c.request_repaint(); });
                }
                s.javas.clone()
            };
            egui::Window::new("set").title_bar(false).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(style::window_frame()).show(ctx, |ui| {
                ui.set_width(520.0);
                if style::window_header(ui, "Настройки", &icons.cross) { self.win_settings = false; self.cfg.save(&self.dirs); }
                ui.label(format!("Оперативная память: {} МБ", self.cfg.ram_mb));
                style::slider(ui, &mut self.cfg.ram_mb, 1024, 16384, 256);
                ui.add_space(4.0);
                ui.label("Java");
                let auto = self.cfg.java_path.is_none();
                if button(ui, "Авто (найти или скачать)", None, if auto { Kind::Green } else { Kind::Gray }, vec2(ui.available_width(), 34.0), true).clicked() { self.cfg.java_path = None; }
                match &javas {
                    None => { ui.label(RichText::new("Ищу Java на компьютере…").color(style::MUTED)); }
                    Some(l) if l.is_empty() => { ui.label(RichText::new("Java не найдена: скачаю нужную при первом запуске").color(style::MUTED)); }
                    Some(l) => egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| {
                        for j in l {
                            let on = self.cfg.java_path.as_ref() == Some(&j.path);
                            let text = format!("Java {}  {}", j.major, j.path.display());
                            if button(ui, &text.chars().take(52).collect::<String>(), None, if on { Kind::Green } else { Kind::Gray }, vec2(ui.available_width(), 30.0), true).clicked() {
                                self.cfg.java_path = Some(j.path.clone());
                            }
                        }
                    }).inner,
                }
                if button(ui, "Обновить поиск Java", None, Kind::Gray, vec2(ui.available_width(), 34.0), true).clicked() { act = Some(Act::RefreshJava); }
                ui.add_space(4.0);
                ui.label("Данные лаунчера");
                ui.label(RichText::new(self.dirs.root.display().to_string()).size(12.0).color(style::MUTED));
                ui.label(RichText::new(if self.dirs.is_portable() { "Портативный режим: включён" } else { "Портативный режим: создай папку KBOKdata рядом с exe" }).size(12.0).color(style::MUTED));
                if button(ui, "Открыть папку лаунчера", Some(&icons.folder), Kind::Gray, vec2(ui.available_width(), 38.0), true).clicked() { act = Some(Act::OpenRoot); }
            });
        }
        if self.win_skins {
            let tex = self.skin_texture(ctx);
            egui::Window::new("skins").title_bar(false).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(style::window_frame()).show(ctx, |ui| {
                ui.set_width(560.0);
                if style::window_header(ui, "Скины", &icons.cross) { self.win_skins = false; self.cfg.save(&self.dirs); }
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(330.0);
                        egui::ScrollArea::vertical().max_height(190.0).auto_shrink([false, true]).show(ui, |ui| {
                            if self.cfg.skins.is_empty() { ui.label(RichText::new("Пока пусто: используется стандартный скин").color(style::MUTED)); }
                            for i in 0..self.cfg.skins.len() {
                                let on = self.cfg.selected_skin == Some(i);
                                if on {
                                    ui.add(egui::TextEdit::singleline(&mut self.cfg.skins[i].name).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
                                } else if button(ui, &self.cfg.skins[i].name.clone(), None, Kind::Gray, vec2(ui.available_width(), 34.0), true).clicked() {
                                    self.cfg.selected_skin = Some(i);
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            let w = (ui.available_width() - 8.0) / 2.0;
                            if button(ui, "Добавить", Some(&icons.plus), Kind::Green, vec2(w, 40.0), true).clicked() { act = Some(Act::PickSkin); }
                            if button(ui, "Удалить", Some(&icons.trash), Kind::Red, vec2(w, 40.0), self.cfg.selected_skin.is_some()).clicked() { act = Some(Act::DeleteSkin); }
                        });
                        ui.add(egui::TextEdit::singleline(&mut self.skin_path_input).hint_text("или путь к PNG…").desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
                        if button(ui, "Добавить по пути", None, Kind::Gray, vec2(ui.available_width(), 34.0), !self.skin_path_input.trim().is_empty()).clicked() {
                            act = Some(Act::AddSkinPath(self.skin_path_input.trim().trim_matches('"').to_string()));
                        }
                    });
                    egui::Frame::none().fill(style::OUT).inner_margin(10.0).show(ui, |ui| {
                        ui.add(egui::Image::new(&tex).fit_to_exact_size(vec2(16.0 * 9.0, 32.0 * 9.0)));
                    });
                });
                ui.label(RichText::new("Скины хранятся в лаунчере. Показ для офлайн-ников в игре — в разработке.").size(12.0).color(style::MUTED));
            });
        }
        if let Some((id, with_data)) = self.confirm_delete.clone() {
            let mut wd = with_data;
            let mut decision: Option<bool> = None;
            egui::Window::new("del").title_bar(false).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(style::window_frame()).show(ctx, |ui| {
                ui.set_width(420.0);
                ui.label(RichText::new(format!("Удалить {id}?")).heading());
                ui.label(RichText::new("Будет удалена сама версия. Миры и настройки останутся, если не отметить пункт ниже.").size(13.0).color(style::MUTED));
                ui.horizontal(|ui| { style::toggle(ui, &mut wd); ui.label("Удалить также миры и настройки"); });
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 8.0) / 2.0;
                    if button(ui, "Отмена", None, Kind::Red, vec2(w, 44.0), true).clicked() { decision = Some(false); }
                    if button(ui, "Удалить", None, Kind::Green, vec2(w, 44.0), true).clicked() { decision = Some(true); }
                });
            });
            match decision {
                Some(true) => act = Some(Act::Delete(id, wd)),
                Some(false) => self.confirm_delete = None,
                None => self.confirm_delete = Some((id, wd)),
            }
        }

        // ——— Действия ———
        match act {
            Some(Act::Play) => self.play(ctx),
            Some(Act::OpenFolder) => if let Some(v) = &self.cfg.last_version { let p = self.dirs.instances().join(v); self.open_dir(p); },
            Some(Act::OpenRoot) => { let p = self.dirs.root.clone(); self.open_dir(p); }
            Some(Act::Shortcut) => self.make_shortcut(),
            Some(Act::Delete(id, with_data)) => {
                self.confirm_delete = None;
                match install::delete_version(&self.dirs, &id, with_data) {
                    Ok(()) => { refresh_installed(&self.dirs, &self.shared); self.note = format!("{id} удалена"); }
                    Err(e) => self.note = e.to_string(),
                }
            }
            Some(Act::PickSkin) => {
                let (sh, c) = (self.shared.clone(), ctx.clone());
                self.rt.spawn_blocking(move || { if let Some(p) = pick_png() { sh.lock().unwrap().picked_skin = Some(p); } c.request_repaint(); });
            }
            Some(Act::AddSkinPath(p)) => { self.add_skin(Path::new(&p)); self.skin_path_input.clear(); }
            Some(Act::DeleteSkin) => self.delete_skin(),
            Some(Act::RefreshJava) => {
                self.shared.lock().unwrap().javas = None;
                let (d, sh, c) = (self.dirs.clone(), self.shared.clone(), ctx.clone());
                self.rt.spawn_blocking(move || { let l = java::detect(&d, true); sh.lock().unwrap().javas = Some(l); c.request_repaint(); });
            }
            None => {}
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) { self.cfg.save(&self.dirs); }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let autoplay = args.iter().position(|a| a == "--play").and_then(|i| args.get(i + 1).cloned());
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([900.0, 620.0]).with_min_inner_size([820.0, 560.0]).with_title("KBOKlaunch Lite"),
        ..Default::default()
    };
    eframe::run_native("KBOKlaunch Lite", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, autoplay)))))
}
