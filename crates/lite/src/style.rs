//! Стиль Minecraft Bedrock: квадратные панели и кнопки с фасками, пиксельный шрифт.
use eframe::egui::*;

pub const OUT: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x1f);
pub const PANEL: Color32 = Color32::from_rgb(0x48, 0x49, 0x4a);
pub const ROW: Color32 = Color32::from_rgb(0x3a, 0x3b, 0x3c);
pub const ROW_HOVER: Color32 = Color32::from_rgb(0x5a, 0x5b, 0x5c);
pub const ROW_SEL: Color32 = Color32::from_rgb(0x2f, 0x6a, 0x1f);
pub const TEXT: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);
pub const MUTED: Color32 = Color32::from_rgb(0xb8, 0xb9, 0xbc);
pub const GREEN: Color32 = Color32::from_rgb(0x3c, 0x85, 0x27);
pub const TITLE: Color32 = Color32::from_rgb(0x0e, 0x10, 0x14);
pub const SIDE: Color32 = Color32::from_rgb(0x11, 0x14, 0x19);
pub const CARD: Color32 = Color32::from_rgb(0x1b, 0x1f, 0x27);
pub const LINE: Color32 = Color32::from_rgb(0x2a, 0x30, 0x3a);
pub const GREEN_BRIGHT: Color32 = Color32::from_rgb(0x6f, 0xe0, 0x3a);
pub const GREEN_DARK: Color32 = Color32::from_rgb(0x2f, 0x7d, 0x16);
pub const ERR: Color32 = Color32::from_rgb(0xff, 0x8a, 0x80);

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Gray, Green, Blue, Red }

#[derive(Clone)]
pub struct Icons {
    pub gear: TextureHandle, pub trash: TextureHandle, pub multiplayer: TextureHandle, pub steve: TextureHandle,
    pub check: TextureHandle, pub folder: TextureHandle, pub shortcut: TextureHandle,
    pub cross: TextureHandle, pub plus: TextureHandle, pub logo: TextureHandle, pub telegram: TextureHandle,
}

fn decode(bytes: &[u8]) -> ColorImage {
    let img = image::load_from_memory(bytes).expect("png").to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, img.as_raw())
}

pub fn load_icons(ctx: &Context) -> Icons {
    let n = |name: &str, b: &[u8]| ctx.load_texture(name, decode(b), TextureOptions::NEAREST);
    Icons {
        gear: n("gear", include_bytes!("../assets/icons/gear.png")),
        trash: n("trash", include_bytes!("../assets/icons/trash.png")),
        multiplayer: n("mp", include_bytes!("../assets/icons/multiplayer.png")),
        steve: n("steve", include_bytes!("../assets/icons/steve.png")),
        check: n("check", include_bytes!("../assets/icons/check.png")),
        folder: n("folder", include_bytes!("../assets/icons/folder.png")),
        shortcut: n("shortcut", include_bytes!("../assets/icons/shortcut.png")),
        cross: n("cross", include_bytes!("../assets/icons/cross.png")),
        plus: n("plus", include_bytes!("../assets/icons/plus.png")),
        logo: ctx.load_texture("logo", decode(include_bytes!("../assets/logo.png")), TextureOptions::LINEAR),
        telegram: n("telegram", include_bytes!("../assets/icons/telegram.png")),
    }
}

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("mc".into(), FontData::from_static(include_bytes!("../assets/Monocraft.ttf")));
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.get_mut(&fam).unwrap().insert(0, "mc".into());
    }
    ctx.set_fonts(fonts);

    let mut st = (*ctx.style()).clone();
    st.text_styles = [
        (TextStyle::Heading, FontId::proportional(20.0)),
        (TextStyle::Body, FontId::proportional(14.0)),
        (TextStyle::Button, FontId::proportional(14.0)),
        (TextStyle::Small, FontId::proportional(11.0)),
        (TextStyle::Monospace, FontId::monospace(12.0)),
    ].into();
    st.spacing.item_spacing = vec2(8.0, 8.0);
    let v = &mut st.visuals;
    v.override_text_color = Some(TEXT);
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(2.0, OUT);
    v.window_rounding = Rounding::ZERO;
    v.menu_rounding = Rounding::ZERO;
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.extreme_bg_color = Color32::from_rgb(0x12, 0x12, 0x13);
    v.selection.bg_fill = GREEN;
    v.selection.stroke = Stroke::new(1.0, TEXT);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.rounding = Rounding::ZERO;
        w.bg_stroke = Stroke::new(2.0, Color32::from_rgb(0x8b, 0x8b, 0x8d));
    }
    ctx.set_style(st);
}

pub const BG: Color32 = Color32::from_rgb(0x14, 0x17, 0x1c);

pub fn paint_bg(ctx: &Context) {
    ctx.layer_painter(LayerId::background()).rect_filled(ctx.screen_rect(), 0.0, BG);
}

fn palette(kind: Kind, hover: bool, enabled: bool) -> (Color32, Color32, Color32, Color32) {
    let c = Color32::from_rgb;
    if !enabled { return (c(0x7c, 0x7c, 0x7e), c(0x8e, 0x8e, 0x90), c(0x5a, 0x5a, 0x5c), c(0x3a, 0x3a, 0x3c)); }
    match (kind, hover) {
        (Kind::Gray, false) => (c(0xd0, 0xd1, 0xd4), c(0xec, 0xed, 0xee), c(0x58, 0x59, 0x5a), c(0x31, 0x32, 0x33)),
        (Kind::Gray, true) => (c(0xe2, 0xe3, 0xe6), c(0xf6, 0xf6, 0xf7), c(0x6a, 0x6b, 0x6c), c(0x31, 0x32, 0x33)),
        (Kind::Green, false) => (c(0x3c, 0x85, 0x27), c(0x52, 0xa5, 0x35), c(0x1d, 0x4d, 0x13), TEXT),
        (Kind::Green, true) => (c(0x47, 0x9a, 0x2f), c(0x62, 0xbb, 0x42), c(0x24, 0x5c, 0x18), TEXT),
        (Kind::Blue, false) => (c(0x2f, 0x7a, 0xe0), c(0x5a, 0xa0, 0xff), c(0x1b, 0x4f, 0xa0), TEXT),
        (Kind::Blue, true) => (c(0x3d, 0x8a, 0xf0), c(0x6c, 0xb0, 0xff), c(0x22, 0x5c, 0xb4), TEXT),
        (Kind::Red, false) => (c(0xd3, 0x32, 0x32), c(0xf0, 0x60, 0x60), c(0x8a, 0x1c, 0x1c), TEXT),
        (Kind::Red, true) => (c(0xe0, 0x42, 0x42), c(0xff, 0x78, 0x78), c(0x9c, 0x24, 0x24), TEXT),
    }
}

/// Квадратная кнопка с фаской, как в Bedrock.
pub fn button(ui: &mut Ui, label: &str, icon: Option<&TextureHandle>, kind: Kind, size: Vec2, enabled: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, if enabled { Sense::click() } else { Sense::hover() });
    if !ui.is_rect_visible(rect) { return resp; }
    let pressed = enabled && resp.is_pointer_button_down_on();
    let (face, hi, lo, txt) = palette(kind, enabled && resp.hovered(), enabled);
    let p = ui.painter();
    p.rect_filled(rect, 0.0, OUT);
    let inner = rect.shrink(2.0);
    p.rect_filled(inner, 0.0, face);
    let (top, bot) = if pressed { (lo, hi) } else { (hi, lo) };
    p.rect_filled(Rect::from_min_size(inner.min, vec2(inner.width(), 2.0)), 0.0, top);
    p.rect_filled(Rect::from_min_max(pos2(inner.left(), inner.bottom() - 3.0), inner.max), 0.0, bot);
    let big = size.y > 56.0;
    let galley = p.layout_no_wrap(label.to_owned(), FontId::proportional(if big { 22.0 } else { 14.0 }), txt);
    let isz = if big { 32.0 } else { 22.0 };
    let iw = if icon.is_some() && !label.is_empty() { isz + 8.0 } else if icon.is_some() { isz } else { 0.0 };
    let total = galley.size().x + iw;
    let mut x = rect.center().x - total / 2.0;
    let cy = rect.center().y + if pressed { 1.0 } else { -1.0 };
    if let Some(t) = icon {
        let tint = if enabled { Color32::WHITE } else { Color32::from_gray(110) };
        p.image(t.id(), Rect::from_min_size(pos2(x, cy - isz / 2.0), vec2(isz, isz)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        x += iw;
    }
    if !label.is_empty() { let gy = cy - galley.size().y / 2.0; p.galley(pos2(x, gy), galley, txt); }
    if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp }
}

pub fn panel<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::none().fill(PANEL).stroke(Stroke::new(2.0, OUT)).inner_margin(Margin::same(10.0)).show(ui, add).inner
}

pub fn window_frame() -> Frame {
    Frame::none().fill(PANEL).stroke(Stroke::new(2.0, OUT)).inner_margin(Margin::same(12.0))
}

/// Заголовок окна с кнопкой закрытия. true — нажали «закрыть».
pub fn window_header(ui: &mut Ui, title: &str, cross: &TextureHandle) -> bool {
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).heading());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button(ui, "", Some(cross), Kind::Gray, vec2(32.0, 32.0), true).clicked() { close = true; }
        });
    });
    ui.add(Separator::default().spacing(4.0));
    close
}

pub fn toggle(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(60.0, 28.0), Sense::click());
    if resp.clicked() { *on = !*on; resp.mark_changed(); }
    let p = ui.painter();
    p.rect_filled(rect, 0.0, OUT);
    let inner = rect.shrink(2.0);
    p.rect_filled(inner, 0.0, Color32::from_rgb(0x3a, 0x3b, 0x3c));
    let half = inner.width() / 2.0;
    let (green, knob) = if *on {
        (Rect::from_min_size(inner.min, vec2(half, inner.height())), Rect::from_min_size(pos2(inner.left() + half, inner.top()), vec2(half, inner.height())))
    } else {
        (Rect::from_min_size(pos2(inner.left() + half, inner.top()), vec2(0.0, inner.height())), Rect::from_min_size(inner.min, vec2(half, inner.height())))
    };
    if *on { p.rect_filled(green, 0.0, GREEN); p.text(green.center(), Align2::CENTER_CENTER, "I", FontId::proportional(14.0), TEXT); }
    p.rect_filled(knob, 0.0, Color32::from_rgb(0xd0, 0xd1, 0xd4));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Ползунок со ступенчатым шагом, как в настройках Bedrock.
pub fn slider(ui: &mut Ui, value: &mut u32, min: u32, max: u32, step: u32) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click_and_drag());
    if let Some(pos) = resp.interact_pointer_pos() {
        let t = ((pos.x - rect.left() - 9.0) / (rect.width() - 18.0)).clamp(0.0, 1.0);
        let raw = min as f32 + t * (max - min) as f32;
        let v = (((raw / step as f32).round() as u32) * step).clamp(min, max);
        if v != *value { *value = v; resp.mark_changed(); }
    }
    let t = (*value - min) as f32 / (max - min) as f32;
    let kx = rect.left() + 9.0 + t * (rect.width() - 18.0);
    let p = ui.painter();
    let track = Rect::from_center_size(pos2(rect.center().x, rect.center().y), vec2(rect.width(), 10.0));
    p.rect_filled(track, 0.0, OUT);
    p.rect_filled(track.shrink(2.0), 0.0, Color32::from_rgb(0x8b, 0x8b, 0x8d));
    p.rect_filled(Rect::from_min_max(track.shrink(2.0).min, pos2(kx, track.shrink(2.0).max.y)), 0.0, GREEN);
    let knob = Rect::from_center_size(pos2(kx, rect.center().y), vec2(18.0, 28.0));
    p.rect_filled(knob, 0.0, OUT);
    p.rect_filled(knob.shrink(2.0), 0.0, Color32::from_rgb(0xd0, 0xd1, 0xd4));
    resp
}

/// Полоса прогресса: тёмный трек + зелёная заливка.
pub fn progress(ui: &mut Ui, fraction: f32, text: &str, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, OUT);
    let inner = rect.shrink(2.0);
    p.rect_filled(inner, 0.0, Color32::from_rgb(0x2a, 0x2b, 0x2c));
    p.rect_filled(Rect::from_min_size(inner.min, vec2(inner.width() * fraction.clamp(0.0, 1.0), inner.height())), 0.0, GREEN);
    p.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(14.0), TEXT);
}
