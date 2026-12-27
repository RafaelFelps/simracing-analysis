//! Reprodução em 3D da volta, de trás do carro ou onboard, desenhada a partir da telemetria.

use super::*;
use crate::charts::meter;
use sra_core::analysis::{Comparison, Grid as Lap};

#[derive(Clone, Copy, PartialEq)]
enum Camera {
    Chase,
    Top,
    Onboard,
}

pub struct Pov {
    /// Instante da sua volta.
    pub t: f32,
    pub playing: bool,
    speed: f32,
    camera: Camera,
    /// Os carros lado a lado no mesmo ponto da pista, em vez de no mesmo instante.
    by_distance: bool,
    /// Pinta as linhas com acelerador e freio.
    pedals: bool,
    zoom: f32,
}

impl Default for Pov {
    fn default() -> Self {
        Pov {
            t: 0.0,
            playing: false,
            speed: 1.0,
            camera: Camera::Chase,
            by_distance: true,
            pedals: false,
            zoom: 1.0,
        }
    }
}

impl Pov {
    #[cfg(test)]
    pub fn show_top(&mut self) {
        self.camera = Camera::Top;
    }

    pub fn start(&mut self, t: f32) {
        (self.t, self.playing) = (t, false);
    }

    /// Avança a reprodução e mantém o instante dentro do trecho.
    pub fn advance(&mut self, ui: &Ui, c: &Comparison, span: (f32, f32)) {
        let (from, to) = (c.mine.time_at(span.0), c.mine.time_at(span.1));
        if self.playing {
            self.t += ui.input(|i| i.stable_dt).min(0.1) * self.speed;
            if self.t >= to {
                self.start(from);
            }
        }
        self.t = self.t.clamp(from, to);
    }

    /// Onde desenhar a referência: no mesmo ponto da pista ou, por tempo, onde ela estaria
    /// se os dois entrassem juntos no trecho.
    pub fn ghost_dist(&self, c: &Comparison, span: (f32, f32)) -> f32 {
        if self.by_distance {
            return c.mine.dist_at(self.t);
        }
        let since = self.t - c.mine.time_at(span.0);
        c.reference.dist_at(c.reference.time_at(span.0) + since)
    }
}

fn toolbar(ui: &mut Ui, v: &mut Pov) {
    ui.horizontal(|ui| {
        let mut choose = |id: &str, now: &str, width: f32, add: &mut dyn FnMut(&mut Ui)| {
            ComboBox::from_id_salt(id)
                .width(width)
                .selected_text(now)
                .show_ui(ui, |ui| add(ui));
        };
        let cameras = [
            (Camera::Chase, "Perseguição"),
            (Camera::Top, "Vista de cima"),
            (Camera::Onboard, "Onboard"),
        ];
        let now = cameras.iter().find(|c| c.0 == v.camera).unwrap().1;
        choose("camera", now, 130.0, &mut |ui| {
            for (c, name) in cameras {
                ui.selectable_value(&mut v.camera, c, name);
            }
        });
        let now = if v.by_distance { "Por distância" } else { "Por tempo" };
        choose("sincronia", now, 130.0, &mut |ui| {
            ui.selectable_value(&mut v.by_distance, true, "Por distância")
                .on_hover_text("Os dois no mesmo ponto da pista: compara a linha");
            ui.selectable_value(&mut v.by_distance, false, "Por tempo")
                .on_hover_text("Os dois entram juntos no trecho: mostra quem abre vantagem");
        });
        let now = if v.pedals { "Linha com pedais" } else { "Só a linha" };
        choose("cor-linha", now, 150.0, &mut |ui| {
            ui.selectable_value(&mut v.pedals, false, "Só a linha");
            ui.selectable_value(&mut v.pedals, true, "Linha com pedais")
                .on_hover_text("Verde acelera, vermelho freia, cinza alivia");
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for (name, k, tip) in [("+", 1.25, "Aproximar"), ("−", 0.8, "Afastar")] {
                if ui.button(name).on_hover_text(tip).clicked() {
                    v.zoom = (v.zoom * k).clamp(0.4, 4.0);
                }
            }
        });
    });
}

/// Cor da linha em um ponto: a do piloto ou a dos pedais.
fn line_color(g: &Lap, i: usize, plain: Color32, pedals: bool) -> Color32 {
    match pedals && g.has_pedals() {
        false => plain,
        _ if g.brake[i] > 0.05 => BAD,
        _ if g.throttle[i] > 0.5 => GOOD,
        _ => INK2,
    }
}

/// A pista vista de cima, centrada no seu carro.
fn top_view(p: &Painter, rect: Rect, c: &Comparison, v: &Pov, d: f32, gd: f32) {
    p.rect_filled(rect, 8, Color32::from_rgb(0x12, 0x17, 0x1f));
    let k = rect.height() / 75.0 * v.zoom;
    let me = lerp3(&c.mine, d);
    let to = |q: [f32; 3]| rect.center() + vec2(q[0] - me[0], q[2] - me[2]) * k;
    let reach = rect.size().length() / k;
    let points = |g: &Lap| -> Vec<usize> {
        let (a, b) = (((d - reach) / g.ds) as i32, ((d + reach) / g.ds) as i32);
        let n = g.n() as i32 - 1;
        (a..=b).map(|i| i.rem_euclid(n) as usize).collect()
    };
    let road: Vec<Pos2> = points(&c.reference)
        .iter()
        .map(|i| to(lerp3(&c.reference, *i as f32 * c.reference.ds)))
        .collect();
    // Largura aproximada: os jogos não publicam as bordas da pista.
    p.add(Shape::line(road.clone(), Stroke::new(HALF_ROAD * 2.0 * k + 3.0, INK2)));
    p.add(Shape::line(
        road,
        Stroke::new(HALF_ROAD * 2.0 * k, Color32::from_rgb(0x40, 0x42, 0x45)),
    ));
    for (g, at, color) in [(&c.reference, gd, REF), (&c.mine, d, MINE)] {
        for w in points(g).windows(2) {
            if w[1] == w[0] + 1 {
                let color = line_color(g, w[0], color, v.pedals);
                let at = |i: usize| to(lerp3(g, i as f32 * g.ds));
                p.line_segment([at(w[0]), at(w[1])], Stroke::new(3.0, color));
            }
        }
        let (a, b) = (lerp3(g, (at - 2.0).max(0.0)), lerp3(g, (at + 2.0).min(g.len)));
        let f = vec2(b[0] - a[0], b[2] - a[2]).normalized();
        let q = to(lerp3(g, at));
        let part = |back: f32, front: f32, half: f32, color: Color32| {
            let (f, r) = (f * k, f.rot90() * k);
            let pts = [(back, -half), (front, -half), (front, half), (back, half)];
            let pts = pts.map(|(x, y)| q + f * x + r * y).to_vec();
            p.add(Shape::convex_polygon(pts, color, Stroke::new(1.0, PAGE)));
        };
        part(-2.3, 2.3, 0.95, color);
        part(-1.3, 0.6, 0.7, color.lerp_to_gamma(Color32::BLACK, 0.6));
        part(-2.4, -2.0, 1.0, color);
    }
}

const HALF_ROAD: f32 = 6.0;
const VIEW: f32 = 420.0;

/// O 3D e os controles de reprodução. Altura zero mostra só os controles.
pub fn player(ui: &mut Ui, c: &Comparison, v: &mut Pov, span: (f32, f32), size: Vec2, show: &mut bool) {
    if size.y > 0.0 {
        toolbar(ui, v);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        if c.mine.has_pos() && c.reference.has_pos() {
            scene(ui.painter(), rect, c, v, span);
        } else {
            let text = "O 3D precisa da posição do carro, que este jogo não informou";
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(14.0),
                INK2,
            );
        }
    }
    ui.horizontal(|ui| {
        let name = if v.playing { "Pausar" } else { "Reproduzir" };
        if ui.add_sized([88.0, 24.0], Button::new(name)).clicked() {
            v.playing = !v.playing;
        }
        for s in [0.25, 0.5, 1.0] {
            ui.selectable_value(&mut v.speed, s, format!("{s}x"));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.checkbox(show, "3D");
            let (from, to) = (c.mine.time_at(span.0), c.mine.time_at(span.1));
            ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(60.0);
            if ui.add(Slider::new(&mut v.t, from..=to).show_value(false)).dragged() {
                v.playing = false;
            }
        });
    });
}

struct Cam {
    eye: [f32; 3],
    fwd: [f32; 3],
    right: [f32; 2],
    center: Pos2,
    f: f32,
}

impl Cam {
    /// `back` metros atrás do carro e `up` acima do chão.
    fn new(g: &Lap, d: f32, rect: Rect, back: f32, up: f32) -> Cam {
        let at = |d: f32| lerp3(g, d.rem_euclid(g.len));
        let (a, b, e) = (at(d - 3.0 - back), at(d + 9.0), at(d - back));
        let v: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
        let h = v[0].hypot(v[2]).max(0.01);
        // Eixo x para a direita: rotação horária no mapa.
        Cam {
            eye: [e[0], e[1] + up, e[2]],
            fwd: [v[0] / h, v[1] / h, v[2] / h],
            right: [-v[2] / h, v[0] / h],
            center: pos2(rect.center().x, rect.top() + rect.height() * 0.36),
            f: (rect.width() * 0.62).min(rect.height() * 1.3),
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

/// Posição na volta. O fim da volta raramente encosta no começo dela, porque o carro cruza
/// a linha em outro ponto da largura; os últimos metros são puxados até lá.
fn lerp3(g: &Lap, d: f32) -> [f32; 3] {
    const JOIN: f32 = 80.0;
    let x = d / g.ds;
    let i = (x as usize).min(g.n() - 2);
    let k = (x - i as f32).clamp(0.0, 1.0);
    let pull = ((d - g.len + JOIN) / JOIN).clamp(0.0, 1.0);
    let last = g.n() - 1;
    std::array::from_fn(|c| {
        let p = g.pos[i][c] + (g.pos[i + 1][c] - g.pos[i][c]) * k;
        p + (g.pos[0][c] - g.pos[last][c]) * pull
    })
}

fn scene(painter: &Painter, rect: Rect, c: &Comparison, v: &Pov, span: (f32, f32)) {
    let p = painter.with_clip_rect(painter.clip_rect().intersect(rect));
    let d = c.mine.dist_at(v.t);
    let gd = v.ghost_dist(c, span);
    let ahead = (gd - d + c.reference.len * 1.5).rem_euclid(c.reference.len) - c.reference.len / 2.0;
    if v.camera == Camera::Top {
        top_view(&p, rect, c, v, d, gd);
        return hud(&p, rect, c, d, ahead, v.by_distance);
    }
    let onboard = v.camera == Camera::Onboard;
    let (back, up) = if onboard { (0.0, 1.15) } else { (9.0, 3.4) };
    let mut cam = Cam::new(&c.mine, d, rect, back, up);
    cam.f *= v.zoom;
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
        let (near, far) = (at(d - back + w[0]), at(d - back + w[1]));
        let fog = (w[0] / VIEW).powi(2);
        let shade = |c: Color32| {
            Color32::from(Rgba::from(c) * (1.0 - fog) + Rgba::from(Color32::from_rgb(0x1d, 0x2a, 0x3a)) * fog)
        };
        let mut strip =
            |a: f32, b: f32, color| quad([side(near, a), side(far, a), side(far, b), side(near, b)], shade(color));
        strip(-HALF_ROAD, HALF_ROAD, Color32::from_rgb(0x3a, 0x3a, 0x3d));
        let i = road.idx((d - back + w[0]).rem_euclid(road.len));
        let corner = road.curv[i].abs() > 0.004;
        let stripe = ((d - back + w[0]) / 3.0) as i32 % 2 == 0;
        let kerb = match (corner, stripe) {
            (true, true) => Color32::from_rgb(0xb8, 0x35, 0x35),
            _ => Color32::from_rgb(0xcc, 0xcc, 0xcc),
        };
        let width = if corner { 0.8 } else { 0.2 };
        strip(-HALF_ROAD - width, -HALF_ROAD, kerb);
        strip(HALF_ROAD, HALF_ROAD + width, kerb);
    }
    // As duas linhas, por cima do asfalto.
    for w in stops.windows(2).rev().filter(|w| w[0] > 2.0) {
        let (from, to) = (d - back + w[0], d - back + w[1]);
        for (g, plain) in [(&c.reference, REF), (&c.mine, MINE)] {
            let (a, b) = (lerp3(g, from.rem_euclid(g.len)), lerp3(g, to.rem_euclid(g.len)));
            let (x, z) = (b[0] - a[0], b[2] - a[2]);
            let h = x.hypot(z).max(0.01);
            let n = [-z / h * 0.14, x / h * 0.14];
            let edge = |q: [f32; 3], s: f32| cam.project([q[0] + n[0] * s, q[1] + 0.02, q[2] + n[1] * s]);
            let color = line_color(g, g.idx(from.rem_euclid(g.len)), plain, v.pedals);
            quad([edge(a, -1.0), edge(b, -1.0), edge(b, 1.0), edge(a, 1.0)], color);
        }
    }

    p.add(Shape::mesh(mesh));

    let me = (!onboard).then_some((&c.mine, d, MINE));
    let other = Some((&c.reference, gd, REF.gamma_multiply(0.55)));
    // O carro mais distante primeiro.
    let close = onboard && ahead < 3.0;
    let other = other.filter(|_| !close);
    let order = if ahead > -4.0 { [other, me] } else { [me, other] };
    for (g, at, color) in order.into_iter().flatten() {
        car(&p, &cam, g, at, color);
    }
    hud(&p, rect, c, d, ahead, v.by_distance);
}

/// Um carro simples: caixa baixa com cabine, orientada pela trajetória.
fn car(p: &Painter, cam: &Cam, g: &Lap, d: f32, color: Color32) {
    let at = |d: f32| lerp3(g, d.rem_euclid(g.len));
    let (q, a, b) = (at(d), at(d - 2.0), at(d + 2.0));
    let (x, z) = (b[0] - a[0], b[2] - a[2]);
    let h = x.hypot(z).max(0.01);
    let (f, r) = ([x / h, z / h], [-z / h, x / h]);
    let slope = (b[1] - a[1]) / h;
    let solid = |back: f32, front: f32, half: f32, low: f32, high: f32, color: Color32| {
        let pt = |along: f32, side: f32, up: f32| {
            cam.project([
                q[0] + f[0] * along + r[0] * side,
                q[1] + slope * along + up,
                q[2] + f[1] * along + r[1] * side,
            ])
            .map(|v| v.0)
        };
        let face = |pts: [(f32, f32, f32); 4], light: f32| {
            let pts: Option<Vec<Pos2>> = pts.iter().map(|v| pt(v.0, v.1, v.2)).collect();
            if let Some(pts) = pts {
                let [cr, cg, cb, ca] = color.to_array();
                let k = |c: u8| (c as f32 * light) as u8;
                let fill = Color32::from_rgba_premultiplied(k(cr), k(cg), k(cb), ca);
                p.add(Shape::convex_polygon(pts, fill, Stroke::NONE));
            }
        };
        // Só as faces que a câmera, sempre atrás, pode ver.
        let eye = (cam.eye[0] - q[0]) * r[0] + (cam.eye[2] - q[2]) * r[1];
        if eye.abs() > half {
            let s = half * eye.signum();
            face(
                [(back, s, low), (front, s, low), (front, s, high), (back, s, high)],
                0.6,
            );
        }
        face(
            [
                (back, -half, high),
                (back, half, high),
                (front, half, high),
                (front, -half, high),
            ],
            1.0,
        );
        face(
            [
                (back, -half, low),
                (back, half, low),
                (back, half, high),
                (back, -half, high),
            ],
            0.75,
        );
    };
    solid(-2.2, 2.3, 0.95, 0.15, 0.7, color);
    solid(-1.3, 0.7, 0.62, 0.7, 1.15, color.lerp_to_gamma(Color32::BLACK, 0.55));
    solid(-2.3, -2.0, 0.95, 0.95, 1.05, color);
}

fn hud(p: &Painter, rect: Rect, c: &Comparison, d: f32, ahead: f32, by_distance: bool) {
    let g = &c.mine;
    let i = g.idx(d);
    let area = Rect::from_min_size(pos2(rect.right() - 236.0, rect.top() + 10.0), vec2(226.0, 62.0));
    p.rect_filled(area, 8, Color32::from_black_alpha(190));
    let text = |x: f32, y: f32, s: String, size: f32, color: Color32| {
        let at = area.left_top() + vec2(x, y);
        p.text(at, Align2::LEFT_CENTER, s, FontId::proportional(size), color);
    };
    text(12.0, 31.0, crate::views::live::gear(g.gear[i] as i32), 34.0, INK);
    text(44.0, 24.0, format!("{:.0}", g.speed[i]), 22.0, INK);
    text(44.0, 46.0, "km/h".into(), 11.0, INK2);
    if g.has_pedals() {
        let bar = |k: f32| Rect::from_min_size(area.min + vec2(94.0 + k * 14.0, 10.0), vec2(9.0, 42.0));
        meter(p, bar(0.0), g.brake[i], BAD);
        meter(p, bar(1.0), g.throttle[i], GOOD);
    }
    text(130.0, 22.0, "Referência".into(), 12.0, INK2);
    let there = if by_distance {
        format!("{:.0} km/h", c.reference.speed[c.reference.idx(d)])
    } else {
        let place = if ahead >= 0.0 { "à frente" } else { "atrás" };
        format!("{:.0} m {place}", ahead.abs())
    };
    text(130.0, 42.0, there, 14.0, INK);
}
