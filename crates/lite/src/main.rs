#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use eframe::egui::{self, Color32, RichText, Rounding, Vec2};
use kbok_core::{auth::Account, config::Config, dirs::Dirs, download::Progress, install, java, launch, manifest};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

const BG: Color32 = Color32::from_rgb(0x14, 0x17, 0x1c);
const PANEL: Color32 = Color32::from_rgb(0x1b, 0x1f, 0x27);
const CARD: Color32 = Color32::from_rgb(0x23, 0x29, 0x33);
const GREEN: Color32 = Color32::from_rgb(0x4f, 0xb0, 0x2a);
const TG: &str = "https://t.me/KBAKEH";

#[derive(Clone, PartialEq)]
enum State { Idle, Busy, Running, Error(String) }

struct Shared {
    versions: Vec<manifest::VersionEntry>,
    state: State,
    log: VecDeque<String>,
}

struct App {
    rt: tokio::runtime::Runtime,
    dirs: Dirs,
    client: kbok_core::reqwest::Client,
    cfg: Config,
    shared: Arc<Mutex<Shared>>,
    progress: Arc<Progress>,
    settings_open: bool,
    autoplay: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, autoplay: Option<String>) -> Self {
        let mut v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.widgets.inactive.weak_bg_fill = CARD;
        v.widgets.inactive.rounding = Rounding::same(8.0);
        v.widgets.hovered.rounding = Rounding::same(8.0);
        v.widgets.active.rounding = Rounding::same(8.0);
        v.selection.bg_fill = GREEN;
        cc.egui_ctx.set_visuals(v);

        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let dirs = Dirs::default_root();
        let client = kbok_core::http_client();
        let shared = Arc::new(Mutex::new(Shared { versions: vec![], state: State::Idle, log: VecDeque::new() }));
        // Список версий грузим в фоне: окно открывается мгновенно.
        {
            let (c, sh, ctx) = (client.clone(), shared.clone(), cc.egui_ctx.clone());
            rt.spawn(async move {
                match manifest::fetch_manifest(&c).await {
                    Ok(m) => sh.lock().unwrap().versions = m.versions,
                    Err(e) => sh.lock().unwrap().state = State::Error(format!("Не удалось получить список версий: {e}")),
                }
                ctx.request_repaint();
            });
        }
        let cfg = Config::load(&dirs);
        Self { rt, dirs, client, cfg, shared, progress: Arc::new(Progress::default()), settings_open: false, autoplay }
    }

    fn play(&mut self, ctx: &egui::Context) {
        let Some(version) = self.cfg.last_version.clone() else { return };
        self.cfg.save(&self.dirs);
        self.progress = Arc::new(Progress::default());
        let (dirs, c, sh, pr, ctx, cfg) = (self.dirs.clone(), self.client.clone(), self.shared.clone(), self.progress.clone(), ctx.clone(), self.cfg.clone());
        sh.lock().unwrap().state = State::Busy;
        self.rt.spawn(async move {
            let res: kbok_core::Result<i32> = async {
                let r = install::install_version(&c, &dirs, &version, pr.clone()).await?;
                let need = r.java_major.unwrap_or(8);
                pr.set_stage("Java");
                let j = match cfg.java_path.clone().or_else(|| java::find_java(&dirs, need)) {
                    Some(j) => j,
                    None => java::download_java(&c, &dirs, need).await?,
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
            let mut s = sh.lock().unwrap();
            s.state = match res {
                Ok(0) => State::Idle,
                Ok(code) => State::Error(format!("Игра завершилась с кодом {code}. Смотри лог ниже.")),
                Err(e) => State::Error(e.to_string()),
            };
            ctx.request_repaint();
        });
    }

    fn make_shortcut(&self) {
        #[cfg(windows)]
        if let (Ok(exe), Some(v)) = (std::env::current_exe(), &self.cfg.last_version) {
            let ps = format!(
                "$d=[Environment]::GetFolderPath('Desktop');$s=(New-Object -COM WScript.Shell).CreateShortcut(\"$d\\Minecraft {v}.lnk\");$s.TargetPath='{}';$s.Arguments='--play {v}';$s.Save()",
                exe.display());
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &ps]).creation_flags(0x0800_0000).spawn();
        }
    }
}

fn pill(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add_sized([ui.available_width().min(140.0).max(80.0), 40.0], egui::Button::new(RichText::new(text).size(14.0)))
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        let (state, versions, log) = {
            let s = self.shared.lock().unwrap();
            (s.state.clone(), s.versions.clone(), s.log.iter().rev().take(6).cloned().collect::<Vec<_>>())
        };
        // Автозапуск по ярлыку: --play <версия>
        if let Some(v) = self.autoplay.take() {
            self.cfg.last_version = Some(v);
            self.play(ctx);
        }
        let busy = state == State::Busy || state == State::Running;

        egui::TopBottomPanel::top("top").frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(16.0, 10.0))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("KBOK").size(22.0).strong().color(Color32::from_rgb(0x6f, 0xd0, 0x3c)));
                ui.label(RichText::new("LAUNCH").size(22.0).strong());
                ui.label(RichText::new("LITE").size(12.0).color(Color32::from_gray(150)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.username).desired_width(150.0).hint_text("Ник (офлайн)"));
                    ui.label(RichText::new("Аккаунт").color(Color32::from_gray(150)));
                });
            });
        });

        egui::SidePanel::left("skins").exact_width(200.0).frame(egui::Frame::none().fill(PANEL).inner_margin(12.0)).show(ctx, |ui| {
            ui.label(RichText::new("Скины").color(Color32::from_gray(150)));
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 120.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 8.0, CARD);
            // Плейсхолдер 2D-превью (следующий шаг: реальный скин из PNG).
            let c = r.center();
            ui.painter().rect_filled(egui::Rect::from_center_size(c - Vec2::new(0.0, 28.0), Vec2::splat(22.0)), 0.0, Color32::from_rgb(0xc6, 0x8a, 0x62));
            ui.painter().rect_filled(egui::Rect::from_center_size(c + Vec2::new(0.0, 5.0), Vec2::new(22.0, 36.0)), 0.0, Color32::from_rgb(0x2b, 0x8f, 0xa8));
            ui.painter().rect_filled(egui::Rect::from_center_size(c + Vec2::new(0.0, 42.0), Vec2::new(22.0, 36.0)), 0.0, Color32::from_rgb(0x3b, 0x3f, 0x8f));
            ui.add_space(6.0);
            ui.add_enabled(false, egui::Button::new("Выбрать скин…").min_size(Vec2::new(ui.available_width(), 32.0)));
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(14.0);
            // Выбор версии
            let show_snap = self.cfg.show_snapshots;
            let sel = self.cfg.last_version.clone().unwrap_or_else(|| "Выбери версию".into());
            ui.add_enabled_ui(!busy, |ui| {
                egui::ComboBox::from_id_salt("ver").width(ui.available_width()).selected_text(RichText::new(sel).size(15.0)).show_ui(ui, |ui| {
                    for v in versions.iter().filter(|v| v.kind == "release" || (show_snap && v.kind == "snapshot")) {
                        ui.selectable_value(&mut self.cfg.last_version, Some(v.id.clone()), &v.id);
                    }
                });
                ui.checkbox(&mut self.cfg.show_snapshots, "Показывать снапшоты");
            });
            ui.add_space(10.0);

            // Большая кнопка ИГРАТЬ / прогресс
            match &state {
                State::Busy => {
                    let stage = self.progress.stage.lock().unwrap().clone();
                    ui.add(egui::ProgressBar::new(self.progress.fraction()).desired_height(36.0).fill(GREEN).text(stage));
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                State::Running => { ui.add_sized([ui.available_width(), 64.0], egui::Label::new(RichText::new("Игра запущена").size(20.0).color(GREEN))); }
                _ => {
                    let can = self.cfg.last_version.is_some() && !self.cfg.username.trim().is_empty();
                    let btn = egui::Button::new(RichText::new("ИГРАТЬ").size(24.0).strong().color(Color32::from_rgb(0x0b, 0x1a, 0x06))).fill(GREEN);
                    if ui.add_enabled(can, btn.min_size(Vec2::new(ui.available_width(), 64.0))).clicked() { self.play(ctx); }
                }
            }
            if let State::Error(e) = &state { ui.colored_label(Color32::from_rgb(0xff, 0x7a, 0x6e), e); }
            ui.add_space(10.0);

            ui.horizontal(|ui| {
                ui.add_enabled(false, egui::Button::new("Мультиплеер").min_size(Vec2::new(96.0, 40.0))).on_disabled_hover_text("Скоро: P2P-сеть как Hamachi");
                if ui.add_sized([96.0, 40.0], egui::Button::new("Ярлык")).on_hover_text("Ярлык на рабочем столе (Windows)").clicked() { self.make_shortcut(); }
                if pill(ui, "Настройки").clicked() { self.settings_open = true; }
                if pill(ui, "Telegram").clicked() { let _ = open::that(TG); }
            });
            if !log.is_empty() {
                ui.add_space(8.0);
                for l in log.iter().rev() { ui.label(RichText::new(l).size(11.0).monospace().color(Color32::from_gray(150))); }
            }
        });

        if self.settings_open {
            egui::Window::new("Настройки").collapsible(false).open(&mut self.settings_open).show(ctx, |ui| {
                ui.add(egui::Slider::new(&mut self.cfg.ram_mb, 1024..=16384).step_by(256.0).text("ОЗУ, МБ"));
                let mut p = self.cfg.java_path.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label("Java:");
                    if ui.add(egui::TextEdit::singleline(&mut p).hint_text("авто (скачается сама)")).changed() {
                        self.cfg.java_path = if p.trim().is_empty() { None } else { Some(p.trim().into()) };
                    }
                });
                if ui.button("Сохранить").clicked() { self.cfg.save(&self.dirs); }
            });
        }
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let autoplay = args.iter().position(|a| a == "--play").and_then(|i| args.get(i + 1).cloned());
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([720.0, 440.0]).with_resizable(false).with_title("KBOKlaunch Lite"),
        ..Default::default()
    };
    eframe::run_native("KBOKlaunch Lite", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, autoplay)))))
}
