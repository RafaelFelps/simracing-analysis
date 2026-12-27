//! Onboard reconstruído: a pista em primeira pessoa, desenhada a partir da telemetria.

use super::*;
use crate::charts::meter;
use sra_core::analysis::{Comparison, Grid as Lap};

pub struct Pov {
    pub t: f32,
    pub playing: bool,
    speed: f32,
    from_ref: bool,
}

impl Default for Pov {
    fn default() -> Self {
        Pov {
            t: 0.0,
            playing: false,
            speed: 1.0,
            from_ref: false,
        }
    }
}

const HALF_ROAD: f32 = 6.0;
const EYE: f32 = 1.15;
const VIEW: f32 = 420.0;

pub fn show(app: &mut App, ui: &mut Ui) {
    title(
        ui,
        "Onboard",
        "Reconstruído da telemetria, com o outro carro como fantasma. A largura da pista é aproximada.",
    );
    if app.metas.is_empty() {
        return no_laps(app, ui);
    }
    lap_pickers(app, ui);
    // `sync_pair` zera o player quando o par muda; preserva um salto pedido pela Análise.
    let wanted = (app.pov.t, app.pov.playing);
    let fresh = app.pair.is_none();
    if !app.sync_pair() {
        return empty(ui, "Escolha duas voltas da mesma pista", "");
    }
    if fresh {
        (app.pov.t, app.pov.playing) = wanted;
    }
    let p = app.pair.as_ref().unwrap();
    let c = &p.cmp;
    let v = &mut app.pov;
    if !c.mine.has_pos() || !c.reference.has_pos() {
        return empty(
            ui,
            "Sem posição do carro nesta volta",
            "O onboard precisa das coordenadas, que este jogo não informou.",
        );
    }
    let (cam, ghost) = if v.from_ref {
        (&c.reference, &c.mine)
    } else {
        (&c.mine, &c.reference)
    };
    let total = *cam.t.last().unwrap();
    if v.playing {
        v.t += ui.input(|i| i.stable_dt).min(0.1) * v.speed;
        if v.t >= total {
            (v.t, v.playing) = (0.0, false);
        }
    }
    ui.horizontal(|ui| {
        if ui.button(if v.playing { "Pausar" } else { "Reproduzir" }).clicked() {
            v.playing = !v.playing;
        }
        for s in [0.25, 0.5, 1.0] {
            ui.selectable_value(&mut v.speed, s, format!("{s}x"));
        }
        ui.separator();
        ui.selectable_value(&mut v.from_ref, false, "Seu carro");
        ui.selectable_value(&mut v.from_ref, true, "Referência");
        ui.separator();
        ui.menu_button("Ir para a curva", |ui| {
            for k in &c.corners {
                if ui.button(&k.name).clicked() {
                    v.t = cam.t[k.seg.0];
                    ui.close();
                }
            }
        });
        ui.label(dim("Linha: verde acelera, vermelho freia, cinza alivia").small());
    });
    ui.spacing_mut().slider_width = ui.available_width() - 90.0;
    ui.add(Slider::new(&mut v.t, 0.0..=total).custom_formatter(|t, _| fmt_time(t as f32)));
    let (rect, _) = ui.allocate_exact_size(ui.available_size() - vec2(0.0, 6.0), Sense::hover());
    scene(ui.painter(), rect, c, cam, ghost, v);
}

struct Cam {
    eye: [f32; 3],
    fwd: [f32; 3],
    right: [f32; 2],
    center: Pos2,
    f: f32,
}

impl Cam {
    fn new(g: &Lap, d: f32, rect: Rect) -> Cam {
        let at = |d: f32| lerp3(g, d.rem_euclid(g.len));
        let (a, b, e) = (at(d - 3.0), at(d + 9.0), at(d));
        let v: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
        let h = v[0].hypot(v[2]).max(0.01);
        // Eixo x para a direita: rotação horária no mapa.
        Cam {
            eye: [e[0], e[1] + EYE, e[2]],
            fwd: [v[0] / h, v[1] / h, v[2] / h],
            right: [-v[2] / h, v[0] / h],
            center: pos2(rect.center().x, rect.top() + rect.height() * 0.42),
            f: rect.width() * 0.62,
        }
    }

    /// (tela, profundidade); `None` atrás da câmera.
    fn project(&self, p: [f32; 3]) -> Option<(Pos2, f32)> {
        let d: [f32; 3] = std::array::from_fn(|i| p[i] - self.eye[i]);
        let z = d[0] * self.fwd[0] + d[2] * self.fwd[2];
        if z < 0.8 {
            return None;
        }
        let x = d[0] * self.right[0] + d[2] * self.right[1];
        let y = d[1] - z * self.fwd[1];
        Some((self.center + vec2(x, -y) * (self.f / z), z))
    }
}

fn lerp3(g: &Lap, d: f32) -> [f32; 3] {
    let x = d / g.ds;
    let i = (x as usize).min(g.n() - 2);
    let k = (x - i as f32).clamp(0.0, 1.0);
    std::array::from_fn(|c| g.pos[i][c] + (g.pos[i + 1][c] - g.pos[i][c]) * k)
}

fn scene(painter: &Painter, rect: Rect, c: &Comparison, cam_lap: &Lap, ghost: &Lap, v: &Pov) {
    let p = painter.with_clip_rect(rect);
    let d = cam_lap.dist_at(v.t);
    let cam = Cam::new(cam_lap, d, rect);
    p.rect_filled(rect, 8, Color32::from_rgb(0x1d, 0x2a, 0x3a));
    p.rect_filled(
        Rect::from_min_max(pos2(rect.left(), cam.center.y), rect.max),
        0,
        Color32::from_rgb(0x1c, 0x2b, 0x1d),
    );

    let road = &c.reference;
    let at = |d: f32| {
        let q = lerp3(road, d.rem_euclid(road.len));
        let (a, b) = (
            lerp3(road, (d - 4.0).rem_euclid(road.len)),
            lerp3(road, (d + 4.0).rem_euclid(road.len)),
        );
        let (x, z) = (b[0] - a[0], b[2] - a[2]);
        let h = x.hypot(z).max(0.01);
        (q, [-z / h, x / h])
    };
    let side = |(q, n): ([f32; 3], [f32; 2]), w: f32| cam.project([q[0] + n[0] * w, q[1], q[2] + n[1] * w]);
    // Uma malha só: polígonos separados deixam emendas visíveis no asfalto.
    let mut mesh = Mesh::default();
    let mut quad = |pts: [Option<(Pos2, f32)>; 4], color: Color32| {
        if let [Some(a), Some(b), Some(c), Some(d)] = pts {
            let i = mesh.vertices.len() as u32;
            for q in [a, b, c, d] {
                mesh.colored_vertex(q.0, color);
            }
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
        }
    };
    // De longe para perto; passo menor onde a perspectiva é mais forte.
    let mut stops = vec![0.6f32];
    while *stops.last().unwrap() < VIEW {
        let s = stops.last().unwrap();
        stops.push(s + (s * 0.08).clamp(0.6, 8.0));
    }
    for w in stops.windows(2).rev() {
        let (near, far) = (at(d + w[0]), at(d + w[1]));
        let fog = (w[0] / VIEW).powi(2);
        let shade = |c: Color32| {
            Color32::from(Rgba::from(c) * (1.0 - fog) + Rgba::from(Color32::from_rgb(0x1d, 0x2a, 0x3a)) * fog)
        };
        let mut strip =
            |a: f32, b: f32, color| quad([side(near, a), side(far, a), side(far, b), side(near, b)], shade(color));
        strip(-HALF_ROAD, HALF_ROAD, Color32::from_rgb(0x3a, 0x3a, 0x3d));
        let i = road.idx((d + w[0]).rem_euclid(road.len));
        let corner = road.curv[i].abs() > 0.004;
        let stripe = ((d + w[0]) / 3.0) as i32 % 2 == 0;
        let kerb = match (corner, stripe) {
            (true, true) => Color32::from_rgb(0xb8, 0x35, 0x35),
            _ => Color32::from_rgb(0xcc, 0xcc, 0xcc),
        };
        let width = if corner { 0.8 } else { 0.2 };
        strip(-HALF_ROAD - width, -HALF_ROAD, kerb);
        strip(HALF_ROAD, HALF_ROAD + width, kerb);
        // A linha segue sempre a referência, que é o que se quer copiar.
        if w[0] > 5.0 && road.has_pedals() {
            let color = if road.brake[i] > 0.05 {
                BAD
            } else if road.throttle[i] > 0.5 {
                GOOD
            } else {
                INK2
            };
            strip(-0.35, 0.35, color);
        }
    }

    p.add(Shape::mesh(mesh));

    let gd = ghost.dist_at(v.t);
    let ahead = (gd - d + road.len * 1.5).rem_euclid(road.len) - road.len / 2.0;
    if ahead > 3.0 && ahead < VIEW {
        let q = lerp3(ghost, gd);
        if let Some((s, z)) = cam.project(q) {
            let k = cam.f / z;
            let body = Rect::from_min_max(s + vec2(-0.95, -1.1) * k, s + vec2(0.95, 0.0) * k);
            p.rect_filled(
                body,
                (0.25 * k).min(12.0),
                if v.from_ref { MINE } else { REF }.gamma_multiply(0.75),
            );
        }
    }

    hud(&p, rect, c, cam_lap, d, v, ahead);
}

fn hud(p: &Painter, rect: Rect, c: &Comparison, g: &Lap, d: f32, v: &Pov, ahead: f32) {
    let i = g.idx(d);
    let sign = if v.from_ref { -1.0 } else { 1.0 };
    let box_ = Rect::from_center_size(pos2(rect.center().x, rect.bottom() - 62.0), vec2(360.0, 96.0));
    p.rect_filled(box_, 10, Color32::from_black_alpha(190));
    let left = box_.left() + 18.0;
    p.text(
        pos2(left, box_.center().y),
        Align2::LEFT_CENTER,
        crate::views::live::gear(g.gear[i] as i32),
        FontId::proportional(52.0),
        INK,
    );
    p.text(
        pos2(left + 58.0, box_.top() + 34.0),
        Align2::LEFT_CENTER,
        format!("{:.0}", g.speed[i]),
        FontId::proportional(34.0),
        INK,
    );
    p.text(
        pos2(left + 58.0, box_.top() + 66.0),
        Align2::LEFT_CENTER,
        "km/h",
        FontId::proportional(13.0),
        INK2,
    );
    let bar = |k: f32| Rect::from_min_size(pos2(left + 150.0 + k * 22.0, box_.top() + 14.0), vec2(14.0, 68.0));
    if g.has_pedals() {
        meter(p, bar(0.0), g.brake[i], BAD);
        meter(p, bar(1.0), g.throttle[i], GOOD);
    }
    let gap_s = c.delta[i.min(c.delta.len() - 1)] * sign;
    let x = left + 214.0;
    p.text(
        pos2(x, box_.top() + 26.0),
        Align2::LEFT_CENTER,
        format!("{gap_s:+.3} s"),
        FontId::proportional(22.0),
        if gap_s > 0.0 { BAD_TEXT } else { GOOD_TEXT },
    );
    let who = if v.from_ref { "Você" } else { "Referência" };
    let place = if ahead >= 0.0 { "à frente" } else { "atrás" };
    p.text(
        pos2(x, box_.top() + 52.0),
        Align2::LEFT_CENTER,
        format!("{who} {:.0} m", ahead.abs()),
        FontId::proportional(13.0),
        INK2,
    );
    p.text(
        pos2(x, box_.top() + 70.0),
        Align2::LEFT_CENTER,
        place,
        FontId::proportional(13.0),
        INK2,
    );
    if let Some(k) = c.corners.iter().find(|k| k.seg.0 <= i && i < k.seg.1) {
        p.text(
            rect.left_top() + vec2(18.0, 14.0),
            Align2::LEFT_TOP,
            &k.name,
            FontId::proportional(28.0),
            INK,
        );
    }
}
