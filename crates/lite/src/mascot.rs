//! Маскот: прыгает вприпрыжку вдоль нижнего края шапки, останавливается, машет рукой.
//! Анимация процедурная: части (голова, руки, туловище) двигаются по отдельности.
use crate::mascot_data as d;
use eframe::egui::epaint::Vertex;
use eframe::egui::*;
use std::f32::consts::{FRAC_PI_2, PI};

pub struct Parts { pub head: TextureHandle, pub front_arm: TextureHandle, pub back_arm: TextureHandle, pub body: TextureHandle }

impl Parts {
    pub fn load(ctx: &Context) -> Self {
        let n = |name: &str, b: &[u8]| {
            let img = image::load_from_memory(b).expect("mascot png").to_rgba8();
            ctx.load_texture(name, ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()), TextureOptions::LINEAR)
        };
        Parts {
            head: n("m-head", include_bytes!("../assets/mascot/head.png")),
            front_arm: n("m-front-arm", include_bytes!("../assets/mascot/front_arm.png")),
            back_arm: n("m-back-arm", include_bytes!("../assets/mascot/back_arm.png")),
            body: n("m-body", include_bytes!("../assets/mascot/body.png")),
        }
    }
}

const PERIOD: f32 = 0.62;   // длительность одного прыжка, сек
const HOP_DIST: f32 = 46.0; // на сколько пикселей уходит за прыжок

pub struct Mascot {
    pub x: f32,
    dir: f32,
    phase: f32,
    walking: bool,
    until: f64,
    hops_left: u32,
    rng: u32,
    boost: bool,
    idle_t: f32,
    t: f64,
}

struct Pose { y: f32, sx: f32, sy: f32, lean: f32, lift: f32, head_dy: f32, head_rot: f32, wave: f32, sway: f32, hop_h: f32 }

impl Mascot {
    pub fn new() -> Self {
        Mascot { x: 40.0, dir: 1.0, phase: 0.0, walking: true, until: 0.0, hops_left: 5, rng: 0x1234_5678, boost: false, idle_t: 0.0, t: 0.0 }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13; self.rng ^= self.rng >> 17; self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Клик по маскоту: один большой прыжок.
    pub fn poke(&mut self) {
        self.walking = true; self.phase = 0.0; self.boost = true; self.hops_left = 1;
    }

    pub fn update(&mut self, now: f64, dt: f32, range: f32) {
        self.t = now;
        let dt = dt.clamp(0.0, 0.05);
        if self.walking {
            let period = PERIOD * if self.boost { 1.3 } else { 1.0 };
            self.phase += dt / period;
            if (0.2..0.8).contains(&self.phase) {
                self.x += self.dir * HOP_DIST * if self.boost { 0.4 } else { 1.0 } * dt / (period * 0.6);
            }
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                self.boost = false;
                self.hops_left = self.hops_left.saturating_sub(1);
                if self.hops_left == 0 { self.walking = false; self.idle_t = 0.0; self.until = now + 1.4 + 2.2 * self.rand() as f64; }
            }
            if self.x < 0.0 { self.x = 0.0; self.dir = 1.0; }
            if self.x > range { self.x = range; self.dir = -1.0; }
        } else {
            self.idle_t += dt;
            if now >= self.until {
                self.walking = true; self.phase = 0.0;
                self.hops_left = 3 + (self.rand() * 6.0) as u32;
                if self.rand() < 0.35 { self.dir = -self.dir; }
            }
        }
    }

    fn pose(&self, h: f32) -> Pose {
        let mut p = Pose { y: 0.0, sx: 1.0, sy: 1.0, lean: 0.0, lift: 0.0, head_dy: 0.0, head_rot: 0.0, wave: 0.0, sway: 0.0, hop_h: h * 0.22 };
        if self.walking {
            p.hop_h = h * if self.boost { 0.8 } else { 0.22 };
            let ph = self.phase;
            if ph < 0.2 {                                   // присед перед прыжком
                let k = (ph / 0.2 * FRAC_PI_2).sin();
                p.sx = 1.0 + 0.10 * k; p.sy = 1.0 - 0.16 * k; p.lean = -0.05 * k; p.head_dy = 0.035 * h * k;
            } else if ph < 0.8 {                            // полёт
                let u = (ph - 0.2) / 0.6;
                p.y = p.hop_h * 4.0 * u * (1.0 - u);
                p.sy = 1.0 + 0.10 * (1.0 - u).powi(2);
                p.sx = 1.0 / p.sy.powf(0.6);
                p.lean = 0.17 * (PI * u).sin();
                p.lift = (PI * u).sin();
                p.head_dy = -0.03 * h * (PI * u).cos();
            } else {                                        // приземление
                let s = (1.0 - (ph - 0.8) / 0.2).powi(2);
                p.sx = 1.0 + 0.12 * s; p.sy = 1.0 - 0.18 * s; p.lean = 0.05 * s;
                p.head_dy = 0.04 * h * s; p.lift = 0.3 * s;
            }
            p.head_rot = -0.5 * p.lean;
        } else {
            let t = self.idle_t;
            p.sy = 1.0 + 0.02 * (t * 3.6).sin();
            p.sx = 1.0 - 0.01 * (t * 3.6).sin();
            p.head_rot = 0.04 * (t * 1.3).sin();
            p.sway = 0.05 * (t * 2.0).sin();
            if (0.5..2.0).contains(&t) { p.wave = 1.0; }  // машет рукой
        }
        p
    }

    pub fn hit_rect(&self, ground: Pos2, height: f32) -> Rect {
        let k = height / d::CANVAS.1;
        Rect::from_min_max(pos2(ground.x - d::CANVAS.0 * k * 0.5, ground.y - height), pos2(ground.x + d::CANVAS.0 * k * 0.5, ground.y))
    }

    /// `ground` — точка касания земли по центру; `height` — высота маскота на экране.
    pub fn draw(&self, painter: &Painter, parts: &Parts, ground: Pos2, height: f32) {
        let k = height / d::CANVAS.1;
        let p = self.pose(height);
        let dir = self.dir;
        // тень
        let sw = d::CANVAS.0 * k * 0.8 * (1.0 - 0.45 * (p.y / p.hop_h.max(1.0)).min(1.0));
        for (i, f) in [1.0f32, 0.78, 0.5].iter().enumerate() {
            let w = sw * f;
            painter.rect_filled(Rect::from_center_size(pos2(ground.x, ground.y + 1.0 + i as f32 * 2.0 - 2.0), vec2(w, 2.0)), 0.0, Color32::from_black_alpha(70));
        }
        let origin = vec2(d::CANVAS.0 / 2.0, d::CANVAS.1);
        let world = |q: Vec2| -> Pos2 {
            let g = (q - origin) * k;
            let g = vec2(g.x * dir * p.sx, g.y * p.sy);
            let (s, c) = (p.lean * dir).sin_cos();
            let g = vec2(c * g.x - s * g.y, s * g.x + c * g.y);
            pos2(ground.x + g.x, ground.y - p.y + g.y)
        };
        let part = |tex: &TextureHandle, r: (f32, f32, f32, f32), pivot: Vec2, rot: f32, off: Vec2| {
            let corners = [vec2(r.0, r.1), vec2(r.0 + r.2, r.1), vec2(r.0 + r.2, r.1 + r.3), vec2(r.0, r.1 + r.3)];
            let (s, c) = rot.sin_cos();
            let mut mesh = Mesh::with_texture(tex.id());
            let uvs = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
            for (corner, uv) in corners.iter().zip(uvs) {
                let q = *corner - pivot;
                let q = vec2(c * q.x - s * q.y, s * q.x + c * q.y) + pivot + off;
                mesh.vertices.push(Vertex { pos: world(q), uv, color: Color32::WHITE });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            painter.add(Shape::mesh(mesh));
        };
        // Передняя рука (слева на картинке) стоит поверх туловища, задняя (справа) спрятана за ним.
        // Наружу: передняя поворачивается в плюс, задняя — в минус.
        let arm_a = 0.12 + 0.55 * p.lift;
        let (front_a, back_a) = (arm_a + p.sway, -(arm_a + p.sway));
        let front_a = if p.wave > 0.0 { 1.15 + 0.3 * (self.idle_t * 15.0).sin() } else { front_a };
        let neck = vec2(d::CANVAS.0 / 2.0, d::HEAD.1 + d::HEAD.3 - 2.0);
        part(&parts.back_arm, d::BACK_ARM, vec2(d::BACK_ARM_PIVOT.0, d::BACK_ARM_PIVOT.1), back_a, Vec2::ZERO);
        part(&parts.body, d::BODY, Vec2::ZERO, 0.0, Vec2::ZERO);
        part(&parts.head, d::HEAD, neck, p.head_rot, vec2(0.0, p.head_dy / k));
        // передняя рука — самый верхний слой, чтобы голова её не перекрывала
        part(&parts.front_arm, d::FRONT_ARM, vec2(d::FRONT_ARM_PIVOT.0, d::FRONT_ARM_PIVOT.1), front_a, Vec2::ZERO);
    }
}
