//! Страницы Lite: игра, скины, аккаунты, настройки, мини-окно запуска и диалоги.
use crate::style::{self, button, Kind};
use crate::{frame, Act, App, LoaderInfo, MsFlow, Page, SkinsTab, State, Tab};
use eframe::egui::{self, vec2, Align, Align2, Color32, Context, Frame, Layout, Margin, RichText, Sense, Stroke};
use kbok_core::{
    config::AccountKind, java::JavaInstall, loaders::{self, Loader, Profile}, manifest::VersionEntry,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

pub type Snap = Snap_;

pub struct Snap_ {
    pub state: State,
    pub versions: Arc<Vec<VersionEntry>>,
    pub installed: Arc<HashSet<String>>,
    pub profiles: Arc<Vec<Profile>>,
    pub log: Vec<String>,
    pub running_since: Option<Instant>,
    pub javas: Option<Vec<JavaInstall>>,
    pub ms: MsFlow,
    pub loader_info: Option<LoaderInfo>,
    pub java_status: Option<String>,
    pub skin_active: bool,
}

impl Snap_ {
    pub fn take(app: &App) -> Self {
        let s = app.shared.lock().unwrap();
        let li = app.cfg.last_version.as_ref().and_then(|v| s.loader_info.get(&(v.clone(), app.loader())).cloned());
        Snap_ {
            state: s.state.clone(), versions: s.versions.clone(), installed: s.installed.clone(), profiles: s.profiles.clone(),
            log: s.log.clone(), running_since: s.running_since, javas: s.javas.clone(), ms: s.ms.clone(), loader_info: li,
            java_status: s.java_status.clone(), skin_active: s.skin_active,
        }
    }
}

pub fn pick_png() -> Option<PathBuf> {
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

fn kind_label(id: &str, kind: &str) -> String {
    match kind {
        "release" => "Релиз".into(), "snapshot" => "Снапшот".into(), "old_beta" => "Beta".into(), "old_alpha" => "Alpha".into(),
        _ => loaders::id_loader(id).map(|l| l.label().to_string()).unwrap_or_else(|| "Своя".into()),
    }
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    Frame::none().fill(style::CARD).stroke(Stroke::new(2.0, style::OUT)).inner_margin(Margin::same(12.0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

fn page_frame() -> Frame { Frame::none().inner_margin(Margin::same(16.0)) }

impl App {
    pub(crate) fn nav(&mut self, ctx: &Context, _act: &mut Option<Act>) {
        let icons = self.icons.clone();
        let grass = self.block_tex(ctx, "grass");
        let avatar = self.avatar_texture(ctx);
        let nick: String = self.cfg.account().name.chars().take(10).collect();
        egui::SidePanel::left("nav").exact_width(88.0).resizable(false).show_separator_line(false)
            .frame(Frame::none().fill(style::SIDE).inner_margin(Margin::symmetric(0.0, 8.0))).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if frame::nav_item(ui, &grass, "Игра", self.page == Page::Play, false).clicked() { self.page = Page::Play; }
            if frame::nav_item(ui, &icons.steve, "Скины", self.page == Page::Skins, true).clicked() { self.page = Page::Skins; }
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                if frame::nav_item(ui, &icons.telegram, "Telegram", false, true).clicked() { let _ = open::that(crate::TG); }
                if frame::nav_item(ui, &icons.gear, "Настройки", self.page == Page::Settings, true).clicked() { self.page = Page::Settings; }
                if frame::nav_item(ui, &avatar, &nick, self.page == Page::Accounts, false).clicked() { self.page = Page::Accounts; }
            });
        });
    }

    pub(crate) fn page_play(&mut self, ctx: &Context, s: &Snap, act: &mut Option<Act>) {
        let icons = self.icons.clone();
        let sel = self.cfg.last_version.clone();
        let loader = self.loader();
        let busy = matches!(s.state, State::Busy | State::Running);
        if let Some(v) = &sel { self.ensure_loader_info(ctx, v, loader); }
        let profile_id = self.profile_id(&s.profiles);
        let sel_installed = if loader == Loader::Vanilla { sel.as_ref().map(|v| s.installed.contains(v)).unwrap_or(false) } else { profile_id.is_some() };
        let icon_name = self.icon_name();
        let icon_tex = self.block_tex(ctx, &icon_name);
        let build = self.selected_build().cloned();

        // Шапка: логотип, карточка выбранной сборки и маскот
        if self.mascot_parts.is_none() { self.mascot_parts = Some(crate::mascot::Parts::load(ctx)); }
        let mut poke = false;
        egui::TopBottomPanel::top("hero").exact_height(138.0).show_separator_line(false)
            .frame(Frame::none().inner_margin(Margin { left: 16.0, right: 16.0, top: 14.0, bottom: 4.0 })).show(ctx, |ui| {
            let panel = ui.max_rect();
            Frame::none().fill(style::CARD).stroke(Stroke::new(2.0, style::OUT)).inner_margin(Margin::symmetric(14.0, 6.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(98.0);
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(&icons.logo).fit_to_exact_size(vec2(98.0 * 720.0 / 203.0, 98.0)));
                    let free = ui.available_width();
                    ui.add_space((free - 270.0).max(12.0));
                    let r = ui.add(egui::ImageButton::new(egui::Image::new(&icon_tex).fit_to_exact_size(vec2(80.0, 80.0))).frame(false));
                    if r.on_hover_text("Сменить иконку и создать ярлык").clicked() { self.shortcut_open = true; self.shortcut_icon = icon_name.clone(); }
                    ui.vertical(|ui| {
                        let title = build.as_ref().map(|b| b.name.clone()).or_else(|| sel.clone()).unwrap_or_else(|| "Выбери версию".into());
                        ui.label(RichText::new(title.chars().take(22).collect::<String>()).heading());
                        let sub = match (&build, &sel) { (Some(_), Some(v)) => format!("{v} · {}", loader.label()), _ => loader.label().to_string() };
                        ui.label(RichText::new(sub).color(style::MUTED));
                        ui.horizontal(|ui| {
                            if sel_installed { ui.add(egui::Image::new(&icons.check).fit_to_exact_size(vec2(16.0, 16.0))); ui.label(RichText::new("Установлена").size(12.0)); }
                            else if sel.is_some() { ui.label(RichText::new("Скачается при запуске").size(12.0).color(style::MUTED)); }
                        });
                    });
                });
            });
            if self.cfg.mascot {
                let h = 60.0;
                let half = crate::mascot_data::CANVAS.0 * (h / crate::mascot_data::CANVAS.1) * 0.5;
                let (left, right) = (panel.left() + 16.0 + half, panel.right() - 16.0 - half);
                let (now, dt) = ctx.input(|i| (i.time, i.stable_dt));
                self.mascot.update(now, dt, (right - left).max(0.0));
                let ground = egui::pos2(left + self.mascot.x, panel.bottom() - 4.0 - 8.0);
                if let Some(parts) = &self.mascot_parts {
                    let hit = self.mascot.hit_rect(ground, h);
                    let resp = ui.interact(hit, egui::Id::new("mascot_hit"), Sense::click());
                    if resp.clicked() { poke = true; }
                    self.mascot.draw(ui.painter(), parts, ground, h);
                }
            }
        });
        if poke { self.mascot.poke(); }
        // анимируем ~30 к/с, только пока окно в фокусе: в фоне нагрузка нулевая
        if self.cfg.mascot && ctx.input(|i| i.viewport().focused.unwrap_or(true)) { ctx.request_repaint_after(std::time::Duration::from_millis(33)); }

        // Правая колонка
        egui::SidePanel::right("actions").exact_width(290.0).resizable(false).show_separator_line(false)
            .frame(Frame::none().inner_margin(Margin { left: 0.0, right: 16.0, top: 8.0, bottom: 16.0 })).show(ctx, |ui| {
            let w = ui.available_width();
            ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                match &s.state {
                    State::Busy => {
                        let st = self.progress.stage.lock().unwrap().clone();
                        style::progress(ui, self.progress.fraction(), &st.chars().take(34).collect::<String>(), 64.0);
                        ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    }
                    State::Running => style::progress(ui, 1.0, "Игра запущена", 64.0),
                    _ => {
                        let ok = sel.is_some() && (loader == Loader::Vanilla || matches!(s.loader_info, Some(LoaderInfo::Ver(_))) || profile_id.is_some());
                        if button(ui, "ИГРАТЬ", None, Kind::Green, vec2(w, 72.0), ok).clicked() { *act = Some(Act::Play); }
                    }
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    style::panel(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if let Some(b) = &build {
                            ui.label("Сборка");
                            if let Some(i) = self.cfg.instances.iter().position(|x| x.id == b.id) {
                                ui.add(egui::TextEdit::singleline(&mut self.cfg.instances[i].name).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
                            }
                        }
                        ui.label(if build.is_some() { "Загрузчик (задан сборкой)" } else { "Загрузчик" });
                        let mut pick: Option<Loader> = None;
                        for row in [&Loader::ALL[..3], &Loader::ALL[3..]] {
                            ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), Layout::left_to_right(Align::Center), |ui| {
                                let bw = (ui.available_width() - 8.0 * (row.len() as f32 - 1.0)) / row.len() as f32;
                                for l in row {
                                    if button(ui, l.label(), None, if *l == loader { Kind::Green } else { Kind::Gray }, vec2(bw, 34.0), !busy && build.is_none()).clicked() { pick = Some(*l); }
                                }
                            });
                        }
                        if let Some(l) = pick {
                            self.cfg.loader = l.key().into();
                            if let Some(v) = &sel {
                                let mut sh = self.shared.lock().unwrap();
                                if matches!(sh.loader_info.get(&(v.clone(), l)), Some(LoaderInfo::Err(_))) { sh.loader_info.remove(&(v.clone(), l)); }
                            }
                        }
                        match (&s.loader_info, loader) {
                            (_, Loader::Vanilla) => {}
                            (Some(LoaderInfo::Ver(v)), _) => { ui.label(RichText::new(format!("{} {v}", loader.label())).size(12.0).color(style::MUTED)); }
                            (Some(LoaderInfo::Unsupported), _) => { ui.label(RichText::new("Нет для этой версии Minecraft").size(12.0).color(style::ERR)); }
                            (Some(LoaderInfo::Err(e)), _) => { ui.label(RichText::new(e).size(12.0).color(style::ERR)); }
                            _ => { ui.label(RichText::new("Ищу версию загрузчика…").size(12.0).color(style::MUTED)); }
                        }
                        if let (State::Error(e), false) = (&s.state, matches!(s.loader_info, Some(LoaderInfo::Err(_)))) { ui.label(RichText::new(e).size(12.0).color(style::ERR)); }
                        else if !self.note.is_empty() { ui.label(RichText::new(&self.note).size(12.0).color(style::MUTED)); }
                    });
                    ui.add_enabled_ui(sel.is_some() && !busy, |ui| {
                        if button(ui, "Создать сборку", Some(&icons.plus), Kind::Gray, vec2(w, 38.0), true).clicked() {
                            self.new_build_open = true;
                            self.new_build_name = format!("{} {}", sel.clone().unwrap_or_default(), loader.label());
                        }
                        if button(ui, "Папка игры", Some(&icons.folder), Kind::Gray, vec2(w, 38.0), true).clicked() { *act = Some(Act::OpenFolder); }
                        if button(ui, "Иконка и ярлык", Some(&icons.shortcut), Kind::Gray, vec2(w, 38.0), true).clicked() { self.shortcut_open = true; self.shortcut_icon = icon_name.clone(); }
                    });
                    if let Some(b) = &build {
                        if button(ui, "Удалить сборку", Some(&icons.trash), Kind::Red, vec2(w, 38.0), !busy).clicked() {
                            self.confirm_delete = Some((b.id.clone(), false, b.name.clone(), true));
                        }
                    } else if button(ui, "Удалить версию", Some(&icons.trash), Kind::Red, vec2(w, 38.0), sel_installed && !busy).clicked() {
                        if let Some(id) = profile_id.clone() {
                            let label = if loader == Loader::Vanilla { id.clone() } else { format!("{id} ({})", loader.label()) };
                            self.confirm_delete = Some((id, false, label, false));
                        }
                    }
                    });
                });
            });
        });

        // Центр: список версий
        egui::CentralPanel::default().frame(Frame::none().inner_margin(Margin { left: 16.0, right: 12.0, top: 8.0, bottom: 16.0 })).show(ctx, |ui| {
            style::panel(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    let bw = (ui.available_width() - 4.0 * 8.0) / 5.0;
                    for (t, name) in [(Tab::Builds, "Сборки"), (Tab::Release, "Релизы"), (Tab::Snapshot, "Снапшоты"), (Tab::Beta, "Beta"), (Tab::Alpha, "Alpha")] {
                        if button(ui, name, None, if self.tab == t { Kind::Green } else { Kind::Gray }, vec2(bw, 34.0), true).clicked() { self.tab = t; }
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Поиск версии…").desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));

                let q = self.search.to_lowercase();
                if self.tab == Tab::Builds {
                    let list: Vec<(String, String, String, String, egui::TextureHandle, bool)> = self.cfg.instances.clone().into_iter()
                        .filter(|b| q.is_empty() || b.name.to_lowercase().contains(&q))
                        .map(|b| {
                            let name = self.cfg.icons.get(&format!("inst:{}", b.id)).cloned().unwrap_or_else(|| Self::default_icon_name(Loader::from_key(&b.loader)).into());
                            let tex = self.block_tex(ctx, &name);
                            let l = Loader::from_key(&b.loader);
                            let inst = if l == Loader::Vanilla { s.installed.contains(&b.mc) } else { s.profiles.iter().any(|p| p.mc == b.mc && p.loader == l) };
                            (b.id, b.name, b.mc, l.label().to_string(), tex, inst)
                        }).collect();
                    if button(ui, "Создать сборку из выбранной версии", Some(&icons.plus), Kind::Green, vec2(ui.available_width(), 38.0), sel.is_some() && !busy).clicked() {
                        self.new_build_open = true;
                        self.new_build_name = format!("{} {}", sel.clone().unwrap_or_default(), loader.label());
                    }
                    if list.is_empty() {
                        ui.label(RichText::new("Сборок пока нет. Выбери версию и загрузчик на других вкладках и нажми «Создать сборку»: у каждой сборки своя папка с мирами, модами и настройками.").size(12.0).color(style::MUTED));
                    }
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        for (id, name, mc, ldr, tex, inst) in &list {
                            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
                            let selected = self.cfg.selected_instance.as_deref() == Some(id.as_str());
                            let bg = if selected { style::ROW_SEL } else if resp.hovered() { style::ROW_HOVER } else { style::ROW };
                            let p = ui.painter();
                            p.rect_filled(rect, 0.0, style::OUT);
                            p.rect_filled(rect.shrink(2.0), 0.0, bg);
                            p.image(tex.id(), egui::Rect::from_center_size(egui::pos2(rect.left() + 28.0, rect.center().y), vec2(34.0, 34.0)),
                                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                            p.text(egui::pos2(rect.left() + 56.0, rect.center().y - 8.0), Align2::LEFT_CENTER, name.chars().take(28).collect::<String>(), egui::FontId::proportional(15.0), style::TEXT);
                            p.text(egui::pos2(rect.left() + 56.0, rect.center().y + 10.0), Align2::LEFT_CENTER, format!("{mc} · {ldr}"), egui::FontId::proportional(12.0), style::MUTED);
                            if *inst { p.image(icons.check.id(), egui::Rect::from_center_size(egui::pos2(rect.right() - 20.0, rect.center().y), vec2(20.0, 20.0)),
                                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE); }
                            if resp.clicked() { self.select_build(id); }
                            if resp.double_clicked() && !busy { self.select_build(id); *act = Some(Act::Play); }
                        }
                    });
                    return;
                }
                let is_inst = |id: &str| -> bool {
                    if loader == Loader::Vanilla { s.installed.contains(id) } else { s.profiles.iter().any(|p| p.mc == id && p.loader == loader) }
                };
                let mut rows: Vec<(String, String, bool)> = s.versions.iter()
                    .filter(|v| self.tab.matches(&v.kind) && (q.is_empty() || v.id.to_lowercase().contains(&q)))
                    .map(|v| (v.id.clone(), v.kind.clone(), is_inst(&v.id))).collect();
                if self.tab == Tab::Release && loader == Loader::Vanilla {
                    let profile_ids: HashSet<&String> = s.profiles.iter().map(|p| &p.id).collect();
                    for id in s.installed.iter() {
                        if !s.versions.iter().any(|v| &v.id == id) && !profile_ids.contains(id) && (q.is_empty() || id.to_lowercase().contains(&q)) {
                            rows.push((id.clone(), "custom".into(), true));
                        }
                    }
                }
                if loader != Loader::Vanilla {
                    // без интернета список версий пуст — показываем хотя бы установленные профили
                    for p in s.profiles.iter().filter(|p| p.loader == loader) {
                        if !s.versions.iter().any(|v| v.id == p.mc) && (q.is_empty() || p.mc.to_lowercase().contains(&q)) { rows.push((p.mc.clone(), "custom".into(), true)); }
                    }
                }
                let key = |id: &str| -> Vec<u32> { id.split(|c: char| !c.is_ascii_digit()).filter_map(|p| p.parse().ok()).collect() };
                rows.sort_by(|a, b| (!a.2).cmp(&!b.2).then_with(|| if a.1 == "custom" && b.1 == "custom" { key(&b.0).cmp(&key(&a.0)) } else { std::cmp::Ordering::Equal }));
                if s.versions.is_empty() && !matches!(s.state, State::Error(_)) { ui.label(RichText::new("Загружаю список версий…").color(style::MUTED)); }

                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, 38.0, rows.len(), |ui, range| {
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
                        p.text(egui::pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, kind_label(id, kind), egui::FontId::proportional(12.0), style::MUTED);
                        if resp.clicked() { self.cfg.last_version = Some(id.clone()); self.cfg.selected_instance = None; self.note.clear(); }
                        if resp.double_clicked() && !busy { self.cfg.last_version = Some(id.clone()); self.cfg.selected_instance = None; *act = Some(Act::Play); }
                    }
                });
            });
        });
    }

    pub(crate) fn page_skins(&mut self, ctx: &Context, act: &mut Option<Act>) {
        let icons = self.icons.clone();
        let acc = self.cfg.account().clone();
        let is_ms = acc.kind == AccountKind::Microsoft;
        // что показывать в 3D: свой скин или выбранный игрок
        let (skin_file, cape_file, slim) = match (self.skins_tab, self.player_sel.and_then(|i| self.cfg.players.get(i))) {
            (SkinsTab::Players, Some(p)) => (p.skin.clone(), p.cape.clone(), p.skin.as_ref().and_then(|f| self.cfg.skins.iter().find(|s| &s.file == f)).map(|s| s.slim).unwrap_or(false)),
            _ => (acc.skin.clone(), acc.cape.clone(), acc.skin.as_ref().and_then(|f| self.cfg.skins.iter().find(|s| &s.file == f)).map(|s| s.slim).unwrap_or(false)),
        };
        let (skin_tex, skin_size) = self.skin_tex3d(ctx, skin_file.as_deref());
        let cape_tex = self.cape_tex3d(ctx, cape_file.as_deref());
        let walking = self.viewer.walking;
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            style::panel(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    for (t, name) in [(SkinsTab::Mine, "Мой скин"), (SkinsTab::Players, "Другие игроки")] {
                        if button(ui, name, None, if self.skins_tab == t { Kind::Green } else { Kind::Gray }, vec2(200.0, 36.0), true).clicked() { self.skins_tab = t; }
                    }
                });
                ui.horizontal_top(|ui| {
                    // ——— левая колонка ———
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 300.0).max(300.0));
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            if self.skins_tab == SkinsTab::Mine { self.skins_mine(ui, &icons, &acc, is_ms, act); }
                            else { self.skins_players(ui, &icons, act); }
                        });
                    });
                    ui.add_space(8.0);
                    // ——— 3D-просмотр ———
                    ui.vertical(|ui| {
                        Frame::none().fill(style::OUT).inner_margin(4.0).show(ui, |ui| {
                            let tex = crate::skin3d::Tex { tex: &skin_tex, size: skin_size };
                            let cape = cape_tex.as_ref().map(|(t, s)| crate::skin3d::Tex { tex: t, size: *s });
                            crate::skin3d::show(ui, vec2(270.0, 360.0), &mut self.viewer, tex, slim, cape);
                        });
                        ui.horizontal(|ui| {
                            let w = (ui.available_width() - 8.0) / 2.0;
                            if button(ui, if walking { "Ходьба: вкл" } else { "Ходьба: выкл" }, None, if walking { Kind::Green } else { Kind::Gray }, vec2(w + 16.0, 36.0), true).clicked() { self.viewer.walking = !self.viewer.walking; }
                            if button(ui, "Сбросить вид", None, Kind::Gray, vec2(w - 8.0, 36.0), true).clicked() { self.viewer.reset(); }
                        });
                        ui.label(RichText::new("Тяни мышью, чтобы вращать").size(11.0).color(style::MUTED));
                    });
                });
            });
        });
        // анимация и вращение — около 30 кадров в секунду, только пока окно в фокусе
        if ctx.input(|i| i.viewport().focused.unwrap_or(true)) { ctx.request_repaint_after(std::time::Duration::from_millis(33)); }
    }

    fn skins_mine(&mut self, ui: &mut egui::Ui, icons: &style::Icons, acc: &kbok_core::config::AccountEntry, is_ms: bool, act: &mut Option<Act>) {
        ui.label(RichText::new(format!("Аккаунт: {} ({})", acc.name, if is_ms { "Microsoft" } else { "офлайн" })).size(12.0).color(style::MUTED));
        ui.label(RichText::new("Скин").heading());
        let assigned = acc.skin.clone();
        egui::ScrollArea::vertical().id_salt("skin_list").max_height(150.0).auto_shrink([false, true]).show(ui, |ui| {
            if button(ui, "Стандартный (Стив)", None, if assigned.is_none() { Kind::Green } else { Kind::Gray }, vec2(ui.available_width(), 34.0), true).clicked() { *act = Some(Act::AssignSkin(None)); }
            for i in 0..self.cfg.skins.len() {
                let file = self.cfg.skins[i].file.clone();
                if assigned.as_deref() == Some(file.as_str()) {
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.skins[i].name).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
                } else if button(ui, &self.cfg.skins[i].name.clone(), None, Kind::Gray, vec2(ui.available_width(), 34.0), true).clicked() {
                    *act = Some(Act::AssignSkin(Some(file)));
                }
            }
        });
        let idx = assigned.as_ref().and_then(|f| self.cfg.skins.iter().position(|s| &s.file == f));
        if let Some(i) = idx {
            let mut slim = self.cfg.skins[i].slim;
            ui.horizontal(|ui| { if style::toggle(ui, &mut slim).changed() { *act = Some(Act::SetSlim(slim)); } ui.label("Тонкие руки (Alex)"); });
        }
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 8.0) / 2.0;
            if button(ui, "Добавить", Some(&icons.plus), Kind::Green, vec2(w, 38.0), true).clicked() { *act = Some(Act::PickSkin); }
            if button(ui, "Удалить", Some(&icons.trash), Kind::Red, vec2(w, 38.0), idx.is_some()).clicked() { if let Some(i) = idx { *act = Some(Act::DeleteSkin(i)); } }
        });
        ui.add(egui::TextEdit::singleline(&mut self.skin_path_input).hint_text("или путь к PNG-скину…").desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
        if button(ui, "Добавить скин по пути", None, Kind::Gray, vec2(ui.available_width(), 32.0), !self.skin_path_input.trim().is_empty()).clicked() {
            *act = Some(Act::AddSkinPath(self.skin_path_input.trim().trim_matches('"').to_string()));
        }
        ui.add_space(6.0);
        ui.label(RichText::new("Плащ").heading());
        if is_ms {
            ui.label(RichText::new("Плащи твоего аккаунта Microsoft").size(12.0).color(style::MUTED));
            let none_active = !acc.ms_capes.iter().any(|c| c.active);
            if button(ui, "Без плаща", None, if none_active { Kind::Green } else { Kind::Gray }, vec2(ui.available_width(), 34.0), true).clicked() { *act = Some(Act::MsCape(Some(None))); }
            for c in &acc.ms_capes {
                if button(ui, &c.alias, None, if c.active { Kind::Green } else { Kind::Gray }, vec2(ui.available_width(), 34.0), true).clicked() { *act = Some(Act::MsCape(Some(Some(c.id.clone())))); }
            }
            if acc.ms_capes.is_empty() { ui.label(RichText::new("На аккаунте нет плащей").size(12.0).color(style::MUTED)); }
            if button(ui, "Обновить список", None, Kind::Gray, vec2(ui.available_width(), 32.0), true).clicked() { *act = Some(Act::MsCape(None)); }
        } else {
            let assigned = acc.cape.clone();
            egui::ScrollArea::vertical().id_salt("cape_list").max_height(130.0).auto_shrink([false, true]).show(ui, |ui| {
                if button(ui, "Без плаща", None, if assigned.is_none() { Kind::Green } else { Kind::Gray }, vec2(ui.available_width(), 34.0), true).clicked() { *act = Some(Act::AssignCape(None)); }
                for i in 0..self.cfg.capes.len() {
                    let file = self.cfg.capes[i].file.clone();
                    if assigned.as_deref() == Some(file.as_str()) {
                        ui.add(egui::TextEdit::singleline(&mut self.cfg.capes[i].name).desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
                    } else if button(ui, &self.cfg.capes[i].name.clone(), None, Kind::Gray, vec2(ui.available_width(), 34.0), true).clicked() {
                        *act = Some(Act::AssignCape(Some(file)));
                    }
                }
            });
            let cidx = assigned.as_ref().and_then(|f| self.cfg.capes.iter().position(|s| &s.file == f));
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 8.0) / 2.0;
                if button(ui, "Загрузить плащ", Some(&icons.plus), Kind::Green, vec2(w, 38.0), true).clicked() { *act = Some(Act::PickCape); }
                if button(ui, "Удалить", Some(&icons.trash), Kind::Red, vec2(w, 38.0), cidx.is_some()).clicked() { if let Some(i) = cidx { *act = Some(Act::DeleteCape(i)); } }
            });
            ui.add(egui::TextEdit::singleline(&mut self.cape_path_input).hint_text("или путь к PNG-плащу (64x32)…").desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
            if button(ui, "Добавить плащ по пути", None, Kind::Gray, vec2(ui.available_width(), 32.0), !self.cape_path_input.trim().is_empty()).clicked() {
                *act = Some(Act::AddCapePath(self.cape_path_input.trim().trim_matches('"').to_string()));
            }
        }
        if !self.note.is_empty() { ui.label(RichText::new(&self.note).size(12.0).color(style::MUTED)); }
    }

    fn skins_players(&mut self, ui: &mut egui::Ui, icons: &style::Icons, act: &mut Option<Act>) {
        ui.label(RichText::new("Другие игроки").heading());
        ui.label(RichText::new("Игроки из этого списка отображаются в игре со скином и плащом (только в офлайн-режиме). Скин игрока, зарегистрированного на Ely.by или в Mojang, подтянется сам по нику. Ники, замеченные в игре, добавляются автоматически.").size(12.0).color(style::MUTED));
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.player_input).hint_text("Ник игрока").desired_width(ui.available_width() - 150.0).margin(vec2(8.0, 8.0)));
            if button(ui, "Добавить", Some(&icons.plus), Kind::Green, vec2(140.0, 38.0), !self.player_input.trim().is_empty()).clicked() { *act = Some(Act::PlayerAdd(self.player_input.clone())); }
        });
        egui::ScrollArea::vertical().id_salt("players").max_height(170.0).auto_shrink([false, true]).show(ui, |ui| {
            if self.cfg.players.is_empty() { ui.label(RichText::new("Список пуст").color(style::MUTED)); }
            for i in 0..self.cfg.players.len() {
                let (name, auto) = (self.cfg.players[i].name.clone(), self.cfg.players[i].auto);
                let label = if auto { format!("{name}  (из игры)") } else { name };
                if button(ui, &label, None, if self.player_sel == Some(i) { Kind::Green } else { Kind::Gray }, vec2(ui.available_width(), 32.0), true).clicked() { self.player_sel = Some(i); }
            }
        });
        if let Some(i) = self.player_sel.filter(|i| *i < self.cfg.players.len()) {
            let p = self.cfg.players[i].clone();
            ui.separator();
            ui.label(RichText::new(&p.name).heading());
            let skin_idx = p.skin.as_ref().and_then(|f| self.cfg.skins.iter().position(|s| &s.file == f));
            let cape_idx = p.cape.as_ref().and_then(|f| self.cfg.capes.iter().position(|s| &s.file == f));
            let next = |cur: Option<usize>, len: usize| -> Option<usize> { match cur { None if len > 0 => Some(0), Some(c) if c + 1 < len => Some(c + 1), _ => None } };
            let skin_label = format!("Скин: {}", skin_idx.map(|k| self.cfg.skins[k].name.clone()).unwrap_or_else(|| "из сети / стандартный".into()));
            if button(ui, &skin_label, None, Kind::Gray, vec2(ui.available_width(), 36.0), true).on_hover_text("Нажимай, чтобы выбрать из библиотеки").clicked() {
                *act = Some(Act::PlayerSkin(i, next(skin_idx, self.cfg.skins.len()).map(|k| self.cfg.skins[k].file.clone())));
            }
            let cape_label = format!("Плащ: {}", cape_idx.map(|k| self.cfg.capes[k].name.clone()).unwrap_or_else(|| "из сети / без плаща".into()));
            if button(ui, &cape_label, None, Kind::Gray, vec2(ui.available_width(), 36.0), true).clicked() {
                *act = Some(Act::PlayerCape(i, next(cape_idx, self.cfg.capes.len()).map(|k| self.cfg.capes[k].file.clone())));
            }
            if button(ui, "Убрать из списка", Some(&icons.trash), Kind::Red, vec2(ui.available_width(), 36.0), true).clicked() { *act = Some(Act::PlayerRemove(i)); }
            ui.label(RichText::new("Скины и плащи берутся из твоих библиотек (вкладка «Мой скин»).").size(11.0).color(style::MUTED));
        }
        if !self.note.is_empty() { ui.label(RichText::new(&self.note).size(12.0).color(style::MUTED)); }
    }

    pub(crate) fn page_accounts(&mut self, ctx: &Context, s: &Snap, act: &mut Option<Act>) {
        let icons = self.icons.clone();
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            style::panel(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.label(RichText::new("Аккаунты").heading());
                egui::ScrollArea::vertical().max_height((ui.available_height() - 250.0).max(100.0)).auto_shrink([false, true]).show(ui, |ui| {
                    for i in 0..self.cfg.accounts.len() {
                        let a = self.cfg.accounts[i].clone();
                        let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
                        let del = ui.interact(egui::Rect::from_min_size(egui::pos2(rect.right() - 42.0, rect.top() + 7.0), vec2(32.0, 32.0)), egui::Id::new(("accdel", i)), Sense::click());
                        let selected = i == self.cfg.selected_account;
                        let bg = if selected { style::ROW_SEL } else if row.hovered() { style::ROW_HOVER } else { style::ROW };
                        let p = ui.painter();
                        p.rect_filled(rect, 0.0, style::OUT);
                        p.rect_filled(rect.shrink(2.0), 0.0, bg);
                        p.image(icons.steve.id(), egui::Rect::from_center_size(egui::pos2(rect.left() + 26.0, rect.center().y), vec2(28.0, 28.0)),
                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                        p.text(egui::pos2(rect.left() + 52.0, rect.center().y), Align2::LEFT_CENTER, &a.name, egui::FontId::proportional(15.0), style::TEXT);
                        p.text(egui::pos2(rect.right() - 56.0, rect.center().y), Align2::RIGHT_CENTER, if a.kind == AccountKind::Microsoft { "Microsoft" } else { "Офлайн" }, egui::FontId::proportional(12.0), style::MUTED);
                        p.image(icons.trash.id(), egui::Rect::from_center_size(del.rect.center(), vec2(22.0, 22.0)), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            if del.hovered() { Color32::WHITE } else { Color32::from_gray(150) });
                        if del.clicked() { *act = Some(Act::DeleteAccount(i)); }
                        else if row.clicked() { *act = Some(Act::SelectAccount(i)); }
                    }
                });
                ui.separator();
                ui.label("Добавить офлайн-аккаунт");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.offline_input).hint_text("Ник").desired_width(ui.available_width() - 215.0).margin(vec2(8.0, 8.0)));
                    if button(ui, "Добавить", Some(&icons.plus), Kind::Green, vec2(180.0, 38.0), !self.offline_input.trim().is_empty()).clicked() { *act = Some(Act::AddOffline(self.offline_input.clone())); }
                });
                ui.add_space(4.0);
                ui.label("Microsoft");
                {
                    match &s.ms {
                        MsFlow::Idle => {
                            if button(ui, "Войти через Microsoft", Some(&icons.steve), Kind::Blue, vec2(280.0, 42.0), true).clicked() { *act = Some(Act::MsLogin); }
                            ui.label(RichText::new("Откроется страница Microsoft: введи на ней показанный код.").size(12.0).color(style::MUTED));
                        }
                        MsFlow::Starting => { ui.label(RichText::new("Связываюсь с Microsoft…").color(style::MUTED)); if button(ui, "Отмена", None, Kind::Red, vec2(160.0, 36.0), true).clicked() { *act = Some(Act::MsCancel); } }
                        MsFlow::Code(d) => {
                            ui.label(format!("Открой {} и введи код:", d.verification_uri));
                            ui.label(RichText::new(&d.user_code).size(30.0).strong().color(Color32::from_rgb(0x6f, 0xd0, 0x3c)));
                            ui.horizontal(|ui| {
                                if button(ui, "Открыть страницу", Some(&icons.telegram), Kind::Blue, vec2(210.0, 38.0), true).clicked() { let _ = open::that(&d.verification_uri); }
                                if button(ui, "Копировать код", None, Kind::Gray, vec2(190.0, 38.0), true).clicked() { ctx.copy_text(d.user_code.clone()); }
                                if button(ui, "Отмена", None, Kind::Red, vec2(120.0, 38.0), true).clicked() { *act = Some(Act::MsCancel); }
                            });
                            ui.label(RichText::new("Жду подтверждения…").size(12.0).color(style::MUTED));
                            ctx.request_repaint_after(std::time::Duration::from_millis(500));
                        }
                        MsFlow::Error(e) => {
                            ui.label(RichText::new(e).size(12.0).color(style::ERR));
                            if button(ui, "Повторить", None, Kind::Gray, vec2(200.0, 38.0), true).clicked() { *act = Some(Act::MsLogin); }
                        }
                    }
                }
                if !self.note.is_empty() { ui.label(RichText::new(&self.note).size(12.0).color(style::MUTED)); }
            });
        });
    }

    pub(crate) fn page_settings(&mut self, ctx: &Context, s: &Snap, act: &mut Option<Act>) {
        let icons = self.icons.clone();
        if s.javas.is_none() { *act = Some(Act::RefreshJava).filter(|_| false); }
        {
            let mut sh = self.shared.lock().unwrap();
            if sh.javas.is_none() {
                let (d, shc, c) = (self.dirs.clone(), self.shared.clone(), ctx.clone());
                sh.javas = Some(vec![]);
                self.rt.spawn_blocking(move || { let l = kbok_core::java::detect(&d, false); shc.lock().unwrap().javas = Some(l); c.request_repaint(); });
            }
        }
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            style::panel(ui, |ui| {
                ui.set_min_size(ui.available_size());
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.label(RichText::new("Настройки").heading());
                    ui.label(format!("Оперативная память: {} МБ", self.cfg.ram_mb));
                    style::slider(ui, &mut self.cfg.ram_mb, 1024, 16384, 256);
                    ui.horizontal(|ui| { style::toggle(ui, &mut self.cfg.close_on_launch); ui.label("Закрывать лаунчер после запуска игры"); });
                    ui.horizontal(|ui| { style::toggle(ui, &mut self.cfg.mascot); ui.label("Анимация маскота"); });
                    ui.horizontal(|ui| { style::toggle(ui, &mut self.cfg.offline_skins); ui.label("Скины и плащи офлайн-игроков в игре"); });
                    ui.horizontal(|ui| { style::toggle(ui, &mut self.cfg.skin_ely); ui.label("Искать скины на Ely.by"); });
                    ui.horizontal(|ui| { style::toggle(ui, &mut self.cfg.skin_mojang); ui.label("Искать скины в Mojang"); });
                    ui.add_space(6.0);
                    ui.label("Java");
                    let auto = self.cfg.java_path.is_none();
                    if button(ui, "Авто (найти на ПК или скачать)", None, if auto { Kind::Green } else { Kind::Gray }, vec2(ui.available_width(), 34.0), true).clicked() { self.cfg.java_path = None; }
                    match &s.javas {
                        Some(l) if !l.is_empty() => for j in l {
                            let on = self.cfg.java_path.as_ref() == Some(&j.path);
                            let text = format!("Java {}  {}", j.major, j.path.display());
                            if button(ui, &text.chars().take(70).collect::<String>(), None, if on { Kind::Green } else { Kind::Gray }, vec2(ui.available_width(), 30.0), true).clicked() { self.cfg.java_path = Some(j.path.clone()); }
                        },
                        _ => { ui.label(RichText::new("Java на компьютере не найдена (или идёт поиск): нужная скачается сама").size(12.0).color(style::MUTED)); }
                    }
                    if button(ui, "Обновить поиск Java", None, Kind::Gray, vec2(ui.available_width(), 34.0), true).clicked() { *act = Some(Act::RefreshJava); }
                    let installing = s.java_status.as_deref().map(|t| t.ends_with('…')).unwrap_or(false);
                    if button(ui, "Скачать последнюю Java", Some(&icons.plus), Kind::Gray, vec2(ui.available_width(), 38.0), !installing).clicked() { *act = Some(Act::InstallJava); }
                    if let Some(t) = &s.java_status { ui.label(RichText::new(t).size(12.0).color(style::MUTED)); }
                    ui.add_space(6.0);
                    ui.label("Microsoft: свой Azure client ID (необязательно)");
                    ui.add(egui::TextEdit::singleline(&mut self.cfg.ms_client_id).hint_text("00000000-0000-0000-0000-000000000000").desired_width(f32::INFINITY).margin(vec2(8.0, 6.0)));
                    ui.label(RichText::new("Оставь пустым: вход работает со встроенным client id. Свой ID нужен только если хочешь входить через собственное приложение Azure.").size(11.0).color(style::MUTED));
                    ui.add_space(6.0);
                    ui.label("Данные лаунчера");
                    ui.label(RichText::new(self.dirs.root.display().to_string()).size(12.0).color(style::MUTED));
                    ui.label(RichText::new(if self.dirs.is_portable() { "Портативный режим: включён" } else { "Портативный режим: создай папку KBOKdata рядом с exe" }).size(12.0).color(style::MUTED));
                    if button(ui, "Открыть папку лаунчера", Some(&icons.folder), Kind::Gray, vec2(ui.available_width(), 38.0), true).clicked() { *act = Some(Act::OpenRoot); }
                });
            });
        });
        if !ctx.input(|i| i.pointer.any_down()) { self.cfg.save(&self.dirs); }
    }

    /// Мини-окно, которое открывает ярлык: прогресс запуска и логи вместо полного лаунчера.
    pub(crate) fn page_mini(&mut self, ctx: &Context, s: &Snap, _act: &mut Option<Act>) {
        let icon_name = self.icon_name();
        let tex = self.block_tex(ctx, &icon_name);
        let loader = self.loader();
        let name = self.selected_build().map(|b| b.name.clone()).or_else(|| self.cfg.last_version.clone()).unwrap_or_default();
        let ver = self.cfg.last_version.clone().unwrap_or_default();
        let nick = self.cfg.account().name.clone();
        egui::CentralPanel::default().frame(page_frame()).show(ctx, |ui| {
            card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(&tex).fit_to_exact_size(vec2(72.0, 72.0)));
                    ui.vertical(|ui| {
                        ui.label(RichText::new(name.chars().take(26).collect::<String>()).heading());
                        ui.label(RichText::new(format!("{ver} · {} · {nick}", loader.label())).color(style::MUTED));
                    });
                });
            });
            ui.add_space(4.0);
            match &s.state {
                State::Busy => {
                    let st = self.progress.stage.lock().unwrap().clone();
                    style::progress(ui, self.progress.fraction(), &st.chars().take(52).collect::<String>(), 40.0);
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                State::Running => style::progress(ui, 1.0, "Игра запущена · окно закроется само", 40.0),
                State::Error(e) => { ui.label(RichText::new(e).color(style::ERR)); }
                State::Idle => { ui.label(RichText::new("Игра закрыта").color(style::MUTED)); }
            }
            ui.add_space(4.0);
            Frame::none().fill(style::OUT).inner_margin(8.0).show(ui, |ui| {
                ui.set_min_height(ui.available_height() - 54.0);
                ui.set_width(ui.available_width());
                if s.log.is_empty() { ui.label(RichText::new("Лог игры появится здесь").monospace().size(11.0).color(style::MUTED)); }
                for l in &s.log { ui.label(RichText::new(l.chars().take(110).collect::<String>()).monospace().size(11.0).color(style::MUTED)); }
            });
            ui.add_space(4.0);
            if button(ui, "Закрыть", None, if matches!(s.state, State::Error(_)) { Kind::Red } else { Kind::Gray }, vec2(ui.available_width(), 40.0), true).clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    pub(crate) fn dialogs(&mut self, ctx: &Context, _s: &Snap, act: &mut Option<Act>) {
        let icons = self.icons.clone();
        if let Some((id, with_data, label, is_build)) = self.confirm_delete.clone() {
            let mut wd = with_data;
            let mut decision: Option<bool> = None;
            egui::Window::new("del").title_bar(false).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(style::window_frame()).show(ctx, |ui| {
                ui.set_width(440.0);
                ui.label(RichText::new(format!("Удалить {label}?")).heading());
                ui.label(RichText::new(if is_build { "Сборка исчезнет из списка. Её папка (миры, моды, настройки) останется, если не отметить пункт ниже." } else { "Будет удалена сама версия. Миры и настройки останутся, если не отметить пункт ниже." }).size(13.0).color(style::MUTED));
                ui.horizontal(|ui| { style::toggle(ui, &mut wd); ui.label(if is_build { "Удалить также папку сборки" } else { "Удалить также миры и настройки" }); });
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 8.0) / 2.0;
                    if button(ui, "Отмена", None, Kind::Red, vec2(w, 44.0), true).clicked() { decision = Some(false); }
                    if button(ui, "Удалить", None, Kind::Green, vec2(w, 44.0), true).clicked() { decision = Some(true); }
                });
            });
            match decision {
                Some(true) => *act = Some(if is_build { Act::DeleteInstance(id, wd) } else { Act::DeleteVersion(id, wd) }),
                Some(false) => self.confirm_delete = None,
                None => self.confirm_delete = Some((id, wd, label, is_build)),
            }
        }
        if self.new_build_open {
            let (mc, loader) = (self.cfg.last_version.clone().unwrap_or_default(), self.loader());
            let mut decision: Option<bool> = None;
            egui::Window::new("newbuild").title_bar(false).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(style::window_frame()).show(ctx, |ui| {
                ui.set_width(440.0);
                ui.label(RichText::new("Новая сборка").heading());
                ui.label(RichText::new(format!("Версия: {mc} · {}. У сборки будет своя папка: миры, моды и настройки не смешиваются с другими.", loader.label())).size(12.0).color(style::MUTED));
                ui.add(egui::TextEdit::singleline(&mut self.new_build_name).hint_text("Название").desired_width(f32::INFINITY).margin(vec2(8.0, 8.0)));
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 8.0) / 2.0;
                    if button(ui, "Отмена", None, Kind::Red, vec2(w, 44.0), true).clicked() { decision = Some(false); }
                    if button(ui, "Создать", None, Kind::Green, vec2(w, 44.0), !self.new_build_name.trim().is_empty()).clicked() { decision = Some(true); }
                });
            });
            match decision { Some(true) => *act = Some(Act::CreateInstance(self.new_build_name.clone())), Some(false) => self.new_build_open = false, None => {} }
        }
        if self.shortcut_open {
            let tiles: Vec<(String, egui::TextureHandle)> = crate::blocks::BLOCKS.iter().map(|(n, _)| (n.to_string(), self.block_tex(ctx, n))).collect();
            let mut close = false;
            let mut create = false;
            let key = self.sel_key();
            let mut chosen: Option<String> = None;
            egui::Window::new("sc").title_bar(false).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).frame(style::window_frame()).show(ctx, |ui| {
                ui.set_width(600.0);
                if style::window_header(ui, "Иконка и ярлык", &icons.cross) { close = true; }
                ui.label(RichText::new("Иконка сборки. Ярлык на рабочем столе запускает игру сразу, без окна лаунчера.").size(12.0).color(style::MUTED));
                egui::ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for (n, t) in &tiles {
                            let (rect, resp) = ui.allocate_exact_size(vec2(60.0, 60.0), Sense::click());
                            let on = self.shortcut_icon == *n;
                            let p = ui.painter();
                            p.rect_filled(rect, 0.0, if on { style::GREEN } else if resp.hovered() { style::ROW_HOVER } else { style::ROW });
                            p.rect_stroke(rect, 0.0, Stroke::new(2.0, style::OUT));
                            p.image(t.id(), rect.shrink(4.0), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                            if resp.on_hover_text(n.replace('_', " ")).clicked() { chosen = Some(n.clone()); }
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if button(ui, "Загрузить свою…", Some(&icons.plus), Kind::Gray, vec2(220.0, 40.0), true).clicked() { *act = Some(Act::PickIcon); }
                    if self.shortcut_icon.contains(['/', '\\']) { ui.label(RichText::new("Своя иконка выбрана").size(12.0).color(style::MUTED)); }
                });
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 8.0) / 2.0;
                    if button(ui, "Готово", None, Kind::Gray, vec2(w, 44.0), true).clicked() { close = true; }
                    if button(ui, "Создать ярлык", Some(&icons.shortcut), Kind::Green, vec2(w, 44.0), true).clicked() { create = true; }
                });
            });
            if let (Some(n), Some(k)) = (chosen, key) { self.cfg.icons.insert(k, n.clone()); self.shortcut_icon = n; }
            if create { *act = Some(Act::ShortcutCreate); }
            else if close { self.shortcut_open = false; self.cfg.save(&self.dirs); }
        }
    }
}
