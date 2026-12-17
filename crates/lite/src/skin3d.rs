//! Трёхмерный просмотр скина и плаща: модель игрока из кубов, вращение мышью, анимация ходьбы.
//! Рисуем сами: грани сортируются по глубине и выводятся как текстурированные четырёхугольники.
use eframe::egui::epaint::Vertex;
use eframe::egui::*;

type V3 = [f32; 3];

#[derive(Clone, Copy, PartialEq)]
enum Part { Head, Body, ArmR, ArmL, LegR, LegL, Cape }

struct Bx { min: V3, size: V3, uv: (f32, f32), inflate: f32, mirror: bool, part: Part, overlay: bool, cape: bool }

pub struct Viewer { pub yaw: f32, pub pitch: f32, pub walking: bool, phase: f32 }

impl Default for Viewer {
    fn default() -> Self { Viewer { yaw: 0.55, pitch: 0.18, walking: true, phase: 0.0 } }
}

impl Viewer {
    pub fn reset(&mut self) { self.yaw = 0.55; self.pitch = 0.18; }
}

struct Face { pts: [V3; 4], uv: [(f32, f32); 4] }

/// Грани куба в раскладке скина Minecraft. Вершины: верх-лево, верх-право, низ-право, низ-лево (если смотреть снаружи).
fn faces(b: &Bx) -> Vec<Face> {
    let (w, h, d) = (b.size[0], b.size[1], b.size[2]);
    let (u, v) = b.uv;
    let inf = b.inflate;
    let (x0, y0, z0) = (b.min[0] - inf, b.min[1] - inf, b.min[2] - inf);
    let (x1, y1, z1) = (b.min[0] + w + inf, b.min[1] + h + inf, b.min[2] + d + inf);
    // области в пикселях атласа: (u, v, ширина, высота)
    let r_front = (u + d, v + d, w, h);
    let r_back = (u + d + w + d, v + d, w, h);
    let (mut r_right, mut r_left) = ((u, v + d, d, h), (u + d + w, v + d, d, h));
    let r_top = (u + d, v, w, d);
    let r_bottom = (u + d + w, v, w, d);
    if b.mirror { std::mem::swap(&mut r_right, &mut r_left); }
    let quad = |r: (f32, f32, f32, f32), flip: bool| -> [(f32, f32); 4] {
        let (a, bb, c, dd) = ((r.0, r.1), (r.0 + r.2, r.1), (r.0 + r.2, r.1 + r.3), (r.0, r.1 + r.3));
        if flip { [bb, a, dd, c] } else { [a, bb, c, dd] }
    };
    let m = b.mirror;
    vec![
        Face { pts: [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]], uv: quad(r_front, m) },
        Face { pts: [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]], uv: quad(r_back, m) },
        Face { pts: [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]], uv: quad(r_right, m) },
        Face { pts: [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]], uv: quad(r_left, m) },
        Face { pts: [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], uv: quad(r_top, m) },
        Face { pts: [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]], uv: quad(r_bottom, m) },
    ]
}

fn model(slim: bool, legacy: bool) -> Vec<Bx> {
    let aw = if slim { 3.0 } else { 4.0 };
    let mut v = Vec::new();
    let mut add = |min: V3, size: V3, uv: (f32, f32), inflate: f32, mirror: bool, part: Part, overlay: bool| {
        v.push(Bx { min, size, uv, inflate, mirror, part, overlay, cape: false });
    };
    add([-4.0, 24.0, -4.0], [8.0, 8.0, 8.0], (0.0, 0.0), 0.0, false, Part::Head, false);
    add([-4.0, 12.0, -2.0], [8.0, 12.0, 4.0], (16.0, 16.0), 0.0, false, Part::Body, false);
    add([-4.0 - aw, 12.0, -2.0], [aw, 12.0, 4.0], (40.0, 16.0), 0.0, false, Part::ArmR, false);
    add([4.0, 12.0, -2.0], [aw, 12.0, 4.0], if legacy { (40.0, 16.0) } else { (32.0, 48.0) }, 0.0, legacy, Part::ArmL, false);
    add([-4.0, 0.0, -2.0], [4.0, 12.0, 4.0], (0.0, 16.0), 0.0, false, Part::LegR, false);
    add([0.0, 0.0, -2.0], [4.0, 12.0, 4.0], if legacy { (0.0, 16.0) } else { (16.0, 48.0) }, 0.0, legacy, Part::LegL, false);
    // слои одежды (во внешнем слое старых скинов только шапка)
    add([-4.0, 24.0, -4.0], [8.0, 8.0, 8.0], (32.0, 0.0), 0.5, false, Part::Head, true);
    if !legacy {
        add([-4.0, 12.0, -2.0], [8.0, 12.0, 4.0], (16.0, 32.0), 0.25, false, Part::Body, true);
        add([-4.0 - aw, 12.0, -2.0], [aw, 12.0, 4.0], (40.0, 32.0), 0.25, false, Part::ArmR, true);
        add([4.0, 12.0, -2.0], [aw, 12.0, 4.0], (48.0, 48.0), 0.25, false, Part::ArmL, true);
        add([-4.0, 0.0, -2.0], [4.0, 12.0, 4.0], (0.0, 32.0), 0.25, false, Part::LegR, true);
        add([0.0, 0.0, -2.0], [4.0, 12.0, 4.0], (0.0, 48.0), 0.25, false, Part::LegL, true);
    }
    v
}

fn rot_x(p: V3, c: V3, a: f32) -> V3 {
    let (s, co) = a.sin_cos();
    let (y, z) = (p[1] - c[1], p[2] - c[2]);
    [p[0], c[1] + y * co - z * s, c[2] + y * s + z * co]
}
fn rot_y(p: V3, c: V3, a: f32) -> V3 {
    let (s, co) = a.sin_cos();
    let (x, z) = (p[0] - c[0], p[2] - c[2]);
    [c[0] + x * co + z * s, p[1], c[2] - x * s + z * co]
}
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }

pub struct Tex<'a> { pub tex: &'a TextureHandle, pub size: [usize; 2] }

/// Рисует модель в `size` и возвращает ответ для перетаскивания. `walking` включает анимацию ходьбы.
pub fn show(ui: &mut Ui, size: Vec2, view: &mut Viewer, skin: Tex, slim: bool, cape: Option<Tex>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    if resp.dragged() {
        let d = resp.drag_delta();
        view.yaw += d.x * 0.012;
        view.pitch = (view.pitch + d.y * 0.008).clamp(-0.25, 0.9);
    }
    let dt = ui.ctx().input(|i| i.stable_dt).clamp(0.0, 0.05);
    if view.walking { view.phase += dt * 6.5; }
    let swing = if view.walking { view.phase.sin() } else { 0.0 };
    let idle = if view.walking { 0.0 } else { (ui.ctx().input(|i| i.time) as f32 * 1.6).sin() * 0.035 };
    let legacy = skin.size[1] * 2 == skin.size[0];
    let atlas = (64.0, if legacy { 32.0 } else { 64.0 });

    let mut boxes = model(slim, legacy);
    if cape.is_some() {
        boxes.push(Bx { min: [-5.0, 8.0, -3.0], size: [10.0, 16.0, 1.0], uv: (0.0, 0.0), inflate: 0.0, mirror: false, part: Part::Cape, overlay: false, cape: true });
    }
    let cape_atlas = cape.as_ref().map(|c| if c.size[0] * 17 == c.size[1] * 22 { (22.0, 17.0) } else { (64.0, 32.0) }).unwrap_or((64.0, 32.0));
    let center: V3 = [0.0, 16.0, 0.0];
    let (yaw, pitch) = (view.yaw, view.pitch);
    let cam_d = 62.0;
    let scale = rect.height() / 40.0;
    let origin = rect.center();

    struct Item { z: f32, pts: [Pos2; 4], uv: [Pos2; 4], cape: bool }
    let mut items: Vec<Item> = Vec::new();
    for b in &boxes {
        for f in faces(b) {
            let mut pts = f.pts;
            for p in pts.iter_mut() {
                // поворот отдельных частей
                match b.part {
                    Part::ArmR => *p = rot_x(*p, [0.0, 24.0, 0.0], swing * 0.85 + idle),
                    Part::ArmL => *p = rot_x(*p, [0.0, 24.0, 0.0], -swing * 0.85 - idle),
                    Part::LegR => *p = rot_x(*p, [0.0, 12.0, 0.0], -swing * 0.85),
                    Part::LegL => *p = rot_x(*p, [0.0, 12.0, 0.0], swing * 0.85),
                    Part::Head => *p = rot_y(*p, [0.0, 24.0, 0.0], if view.walking { (view.phase * 0.5).sin() * 0.22 } else { 0.0 }),
                    Part::Cape => {
                        *p = rot_y(*p, [0.0, 16.0, -2.5], std::f32::consts::PI);   // внешняя сторона плаща смотрит назад
                        *p = rot_x(*p, [0.0, 24.0, -2.0], 0.10 + swing.abs() * 0.30 + idle * 2.0);
                    }
                    Part::Body => {}
                }
                *p = rot_y(*p, center, yaw);
                *p = rot_x(*p, center, pitch);
            }
            let n = cross(sub(pts[3], pts[0]), sub(pts[1], pts[0]));
            let c = [(pts[0][0] + pts[2][0]) / 2.0, (pts[0][1] + pts[2][1]) / 2.0, (pts[0][2] + pts[2][2]) / 2.0];
            let to_cam = sub([center[0], center[1], cam_d], c);
            if dot(n, to_cam) <= 0.0 { continue; }
            let (aw, ah) = if b.cape { cape_atlas } else { atlas };
            let proj = |p: V3| -> Pos2 {
                let s = cam_d / (cam_d - p[2]);
                pos2(origin.x + (p[0] - center[0]) * s * scale, origin.y - (p[1] - center[1]) * s * scale)
            };
            items.push(Item {
                z: c[2] + if b.overlay { 0.05 } else { 0.0 },
                pts: [proj(pts[0]), proj(pts[1]), proj(pts[2]), proj(pts[3])],
                uv: [pos2(f.uv[0].0 / aw, f.uv[0].1 / ah), pos2(f.uv[1].0 / aw, f.uv[1].1 / ah), pos2(f.uv[2].0 / aw, f.uv[2].1 / ah), pos2(f.uv[3].0 / aw, f.uv[3].1 / ah)],
                cape: b.cape,
            });
        }
    }
    items.sort_by(|a, b| a.z.partial_cmp(&b.z).unwrap_or(std::cmp::Ordering::Equal));

    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, Color32::from_rgb(0x12, 0x14, 0x18));
    // тень на «земле»
    let ground = origin + vec2(0.0, 16.0 * scale * (1.0 - 0.18 * pitch));
    p.add(Shape::ellipse_filled(ground, vec2(9.0 * scale, 2.5 * scale * (0.4 + pitch)), Color32::from_black_alpha(90)));
    for it in &items {
        let tex = if it.cape { cape.as_ref().map(|c| c.tex) } else { Some(skin.tex) };
        let Some(tex) = tex else { continue };
        let mut mesh = Mesh::with_texture(tex.id());
        for k in 0..4 { mesh.vertices.push(Vertex { pos: it.pts[k], uv: it.uv[k], color: Color32::WHITE }); }
        mesh.indices.extend([0, 1, 2, 0, 2, 3]);
        p.add(Shape::mesh(mesh));
    }
    resp
}

/// Скин считается «тонким» (Alex), если в области четвёртого столбца руки всё прозрачно.
pub fn is_slim(img: &image::RgbaImage) -> bool {
    if img.width() != 64 || img.height() != 64 { return false; }
    (20..32).all(|y| (54..56).all(|x| img.get_pixel(x, y).0[3] == 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steve_is_not_slim_and_alex_is() {
        let steve = image::load_from_memory(include_bytes!("../assets/steve.png")).unwrap().to_rgba8();
        assert!(!is_slim(&steve));
        let mut alex = steve.clone();
        for y in 20..32 { for x in 54..56 { alex.put_pixel(x, y, image::Rgba([0, 0, 0, 0])); } }
        assert!(is_slim(&alex));
    }
    #[test]
    fn box_has_six_faces_with_uv_inside_atlas() {
        let b = Bx { min: [0.0; 3], size: [8.0, 8.0, 8.0], uv: (0.0, 0.0), inflate: 0.0, mirror: false, part: Part::Head, overlay: false, cape: false };
        let f = faces(&b);
        assert_eq!(f.len(), 6);
        for face in f { for (u, v) in face.uv { assert!((0.0..=32.0).contains(&u) && (0.0..=16.0).contains(&v)); } }
    }
}
