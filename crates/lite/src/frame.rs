//! Собственная рамка окна: заголовок с кнопками, перетаскивание, растягивание за края, боковая навигация.
use crate::style::*;
use eframe::egui::viewport::{ResizeDirection, ViewportCommand};
use eframe::egui::*;

const FULL_UV: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1.0, 1.0) };

pub fn title_bar(ctx: &Context, title: &str, logo: &TextureHandle) {
    TopBottomPanel::top("titlebar").exact_height(36.0).show_separator_line(false)
        .frame(Frame::none().fill(TITLE)).show(ctx, |ui| {
        let rect = ui.max_rect();
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let bw = 46.0;
        let drag_rect = Rect::from_min_max(rect.min, pos2(rect.right() - bw * 3.0, rect.bottom()));
        let drag = ui.interact(drag_rect, Id::new("title_drag"), Sense::click_and_drag());
        if drag.drag_started_by(PointerButton::Primary) { ctx.send_viewport_cmd(ViewportCommand::StartDrag); }
        if drag.double_clicked() { ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)); }
        let p = ui.painter().clone();
        p.image(logo.id(), Rect::from_min_size(pos2(rect.left() + 12.0, rect.top() + 8.0), vec2(20.0, 20.0)), FULL_UV, Color32::WHITE);
        p.text(pos2(rect.left() + 40.0, rect.center().y), Align2::LEFT_CENTER, title, FontId::proportional(13.0), MUTED);
        for i in 0..3usize {
            let r = Rect::from_min_size(pos2(rect.right() - bw * (3 - i) as f32, rect.top()), vec2(bw, 36.0));
            let resp = ui.interact(r, Id::new(("winbtn", i)), Sense::click());
            if resp.hovered() { p.rect_filled(r, 0.0, if i == 2 { Color32::from_rgb(0xc4, 0x2b, 0x1c) } else { LINE }); }
            let c = r.center();
            let px = |x: f32, y: f32, w: f32, h: f32| p.rect_filled(Rect::from_min_size(pos2(x, y), vec2(w, h)), 0.0, TEXT);
            match i {
                0 => { px(c.x - 5.0, c.y + 3.0, 10.0, 2.0); }
                1 => { px(c.x - 5.0, c.y - 5.0, 10.0, 2.0); px(c.x - 5.0, c.y + 3.0, 10.0, 2.0); px(c.x - 5.0, c.y - 5.0, 2.0, 10.0); px(c.x + 3.0, c.y - 5.0, 2.0, 10.0); }
                _ => for k in (-4..=4).step_by(2) { px(c.x + k as f32 - 1.0, c.y + k as f32 - 1.0, 2.0, 2.0); px(c.x + k as f32 - 1.0, c.y - k as f32 - 1.0, 2.0, 2.0); },
            }
            if resp.clicked() {
                ctx.send_viewport_cmd(match i { 0 => ViewportCommand::Minimized(true), 1 => ViewportCommand::Maximized(!maximized), _ => ViewportCommand::Close });
            }
        }
    });
}

/// Растягивание окна за края (у окна без системной рамки) и тонкая обводка.
pub fn resize_and_outline(ctx: &Context) {
    let rect = ctx.screen_rect();
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("win_outline")));
    if maximized {
        p.rect_stroke(rect.shrink(0.5), 0.0, Stroke::new(1.0, GREEN_DARK));
    } else {
        // пиксельная двойная рамка в цветах логотипа: яркий внешний слой и тёмный внутренний
        p.rect_stroke(rect.shrink(1.5), 0.0, Stroke::new(3.0, GREEN_BRIGHT));
        p.rect_stroke(rect.shrink(4.0), 0.0, Stroke::new(2.0, GREEN_DARK));
        // «уголки»: внешние пиксели в углах возвращаем фону для ступенчатого вида
        for (cx, cy) in [(rect.left(), rect.top()), (rect.right() - 3.0, rect.top()), (rect.left(), rect.bottom() - 3.0), (rect.right() - 3.0, rect.bottom() - 3.0)] {
            p.rect_filled(Rect::from_min_size(pos2(cx, cy), vec2(3.0, 3.0)), 0.0, BG);
        }
    }
    if ctx.input(|i| i.viewport().maximized.unwrap_or(false)) { return; }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let m = 6.0;
    let (l, r, t, b) = (pos.x < rect.left() + m, pos.x > rect.right() - m, pos.y < rect.top() + m, pos.y > rect.bottom() - m);
    let dir = match (l, r, t, b) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNwSe)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNeSw)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeNeSw)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeNwSe)),
        (true, ..) => Some((ResizeDirection::West, CursorIcon::ResizeHorizontal)),
        (_, true, ..) => Some((ResizeDirection::East, CursorIcon::ResizeHorizontal)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeVertical)),
        (_, _, _, true) => Some((ResizeDirection::South, CursorIcon::ResizeVertical)),
        _ => None,
    };
    if let Some((d, cursor)) = dir {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) { ctx.send_viewport_cmd(ViewportCommand::BeginResize(d)); }
    }
}

/// Пункт боковой навигации: иконка сверху, подпись снизу.
pub fn nav_item(ui: &mut Ui, icon: &TextureHandle, label: &str, selected: bool, tint_icon: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::click());
    let p = ui.painter();
    if selected { p.rect_filled(rect, 0.0, CARD); p.rect_filled(Rect::from_min_size(rect.min + vec2(7.0, 0.0), vec2(4.0, rect.height())), 0.0, GREEN); }
    else if resp.hovered() { p.rect_filled(rect, 0.0, Color32::from_rgb(0x18, 0x1c, 0x23)); }
    let tint = if tint_icon && !selected && !resp.hovered() { Color32::from_gray(190) } else { Color32::WHITE };
    p.image(icon.id(), Rect::from_center_size(pos2(rect.center().x, rect.top() + 24.0), vec2(30.0, 30.0)), FULL_UV, tint);
    p.text(pos2(rect.center().x, rect.bottom() - 12.0), Align2::CENTER_CENTER, label, FontId::proportional(11.0), if selected { TEXT } else { MUTED });
    resp.on_hover_cursor(CursorIcon::PointingHand)
}
