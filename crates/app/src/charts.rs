//! Gráficos por distância. Todos compartilham janela visível e cursor.

use crate::theme::*;
use eframe::egui::*;
use sra_core::analysis::{Corner, Grid};

#[derive(Clone, Copy, PartialEq)]
pub struct Span {
    /// Trecho visível, em metros.
    pub from: f32,
    pub to: f32,
    pub cursor: Option<f32>,
}

impl Span {
    pub fn full(len: f32) -> Self {
        Span {
            from: 0.0,
            to: len,
            cursor: None,
        }
    }
}

pub struct Series<'a> {
    pub name: &'a str,
    pub color: Color32,
    pub data: &'a [f32],
}

pub struct Chart<'a> {
    pub title: &'a str,
    pub unit: &'a str,
    pub height: f32,
    pub decimals: usize,
    /// Faixa fixa do eixo; sem ela, ajusta aos dados visíveis.
    pub range: Option<(f32, f32)>,
    /// Preenche a diferença em relação a zero: vermelho acima, verde abaixo.
    pub signed: bool,
    pub series: &'a [Series<'a>],
}

const LEFT: f32 = 46.0;
/// Ganho no mapa: distinguível do vermelho também para daltônicos.
pub const GAIN: Color32 = Color32::from_rgb(0x00, 0xa8, 0x88);

pub fn legend(ui: &mut Ui, items: &[(&str, Color32)]) {
    ui.horizontal(|ui| {
        for (name, c) in items {
            let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
            ui.painter()
                .line_segment([r.left_center(), r.right_center()], Stroke::new(3.0, *c));
            ui.label(*name);
            ui.add_space(8.0);
        }
    });
}

impl Chart<'_> {
    pub fn show(&self, ui: &mut Ui, ds: f32, len: f32, corners: &[Corner], win: &mut Span) {
        let (outer, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), self.height + 20.0), Sense::click_and_drag());
        let plot = Rect::from_min_max(outer.min + vec2(LEFT, 20.0), outer.max);
        let p = ui.painter().with_clip_rect(outer);
        navigate(ui, &resp, plot, len, win);

        let n = self.series.iter().map(|s| s.data.len()).min().unwrap_or(0);
        if n < 2 {
            return;
        }
        let idx = |d: f32| ((d / ds).round().max(0.0) as usize).min(n - 1);
        let (i0, i1) = (idx(win.from), idx(win.to));
        let (lo, hi) = self.range.unwrap_or_else(|| {
            let (mut lo, mut hi) = self
                .series
                .iter()
                .flat_map(|s| &s.data[i0..=i1])
                .fold((f32::MAX, f32::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
            if self.signed {
                (lo, hi) = (lo.min(0.0), hi.max(0.0));
            }
            let pad = ((hi - lo) * 0.08).max(if self.signed { 0.02 } else { 1.0 });
            (lo - pad, hi + pad)
        });
        let x = |d: f32| plot.left() + (d - win.from) / (win.to - win.from) * plot.width();
        let y = |v: f32| plot.bottom() - (v - lo) / (hi - lo) * plot.height();
        let font = FontId::proportional(11.0);

        for v in ticks(lo, hi, (self.height / 38.0).max(2.0)) {
            let c = if self.signed && v.abs() < 1e-6 { AXIS } else { GRID };
            p.line_segment([pos2(plot.left(), y(v)), pos2(plot.right(), y(v))], Stroke::new(1.0, c));
            let digits = if hi - lo < 3.0 { 1 + (hi - lo < 0.6) as usize } else { 0 };
            p.text(
                pos2(plot.left() - 6.0, y(v)),
                Align2::RIGHT_CENTER,
                format!("{v:.digits$}"),
                font.clone(),
                INK2,
            );
        }
        let area = p.with_clip_rect(plot);
        for c in corners {
            let cx = x(c.apex as f32 * ds);
            area.line_segment([pos2(cx, plot.top()), pos2(cx, plot.bottom())], Stroke::new(1.0, GRID));
        }
        // Uma amostra por pixel basta; mais que isso só serrilha.
        let step = ((i1 - i0) as f32 / plot.width()).max(1.0);
        let picks: Vec<usize> = (0..)
            .map(|k| i0 + (k as f32 * step) as usize)
            .take_while(|i| *i < i1)
            .chain([i1])
            .collect();
        for s in self.series {
            if self.signed {
                let mut m = Mesh::default();
                for (k, &i) in picks.iter().enumerate() {
                    let c = if s.data[i] > 0.0 { BAD } else { GOOD }.gamma_multiply(0.35);
                    let cx = x(i as f32 * ds);
                    m.colored_vertex(pos2(cx, y(0.0)), c);
                    m.colored_vertex(pos2(cx, y(s.data[i])), c);
                    if k > 0 {
                        let v = 2 * k as u32;
                        m.add_triangle(v - 2, v - 1, v);
                        m.add_triangle(v - 1, v, v + 1);
                    }
                }
                area.add(Shape::mesh(m));
            }
            let pts = picks.iter().map(|&i| pos2(x(i as f32 * ds), y(s.data[i]))).collect();
            area.add(Shape::line(pts, Stroke::new(2.0, s.color)));
        }

        // Cabeçalho: título e, sob o cursor, os valores.
        let head = pos2(plot.left(), outer.top() + 9.0);
        let t = p.text(
            head,
            Align2::LEFT_CENTER,
            format!("{} ({})", self.title, self.unit),
            FontId::proportional(12.0),
            INK2,
        );
        let Some(d) = win.cursor.filter(|d| *d >= win.from && *d <= win.to) else {
            return;
        };
        let i = idx(d);
        area.line_segment(
            [pos2(x(d), plot.top()), pos2(x(d), plot.bottom())],
            Stroke::new(1.0, INK2),
        );
        let mut hx = t.right() + 16.0;
        for s in self.series {
            area.circle(pos2(x(d), y(s.data[i])), 4.0, s.color, Stroke::new(2.0, SURFACE));
            p.line_segment([pos2(hx, head.y), pos2(hx + 10.0, head.y)], Stroke::new(3.0, s.color));
            let sign = if self.signed { "+" } else { "" };
            let v = s.data[i];
            let text = if sign == "+" {
                format!("{v:+.*}", self.decimals)
            } else {
                format!("{v:.*}", self.decimals)
            };
            let name = if s.name.is_empty() {
                text
            } else {
                format!("{} {text}", s.name)
            };
            hx = p
                .text(
                    pos2(hx + 14.0, head.y),
                    Align2::LEFT_CENTER,
                    name,
                    FontId::proportional(12.0),
                    INK,
                )
                .right()
                + 14.0;
        }
    }
}

/// Ctrl + roda = zoom, arrastar = mover, duplo clique = volta inteira.
fn navigate(ui: &Ui, resp: &Response, plot: Rect, len: f32, win: &mut Span) {
    let span = win.to - win.from;
    let at = |px: f32| win.from + ((px - plot.left()) / plot.width()).clamp(0.0, 1.0) * span;
    if let Some(p) = resp.hover_pos() {
        let d = at(p.x);
        win.cursor = Some(d);
        let scroll = ui.input(|i| {
            if i.modifiers.ctrl {
                i.zoom_delta().ln() * 200.0
            } else {
                0.0
            }
        });
        if scroll != 0.0 {
            let k = (-scroll * 0.004).exp();
            let s = (span * k).clamp(100.0_f32.min(len), len);
            let f = (d - win.from) / span;
            win.from = (d - f * s).clamp(0.0, len - s);
            win.to = win.from + s;
        }
    }
    if resp.dragged() {
        let s = win.to - win.from;
        win.from = (win.from - resp.drag_delta().x / plot.width() * s).clamp(0.0, len - s);
        win.to = win.from + s;
    }
    if resp.double_clicked() {
        (win.from, win.to) = (0.0, len);
    }
}

fn ticks(lo: f32, hi: f32, count: f32) -> Vec<f32> {
    let raw = (hi - lo) / count;
    let mag = 10f32.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw)
        .unwrap_or(raw);
    let first = (lo / step).ceil() as i32;
    (first..)
        .map(|k| k as f32 * step)
        .take_while(|v| *v <= hi)
        .take(20)
        .collect()
}

/// Mapa da pista. Com `delta`, a cor mostra onde o tempo é perdido ou ganho.
pub fn track_map(
    ui: &mut Ui,
    size: Vec2,
    g: &Grid,
    delta: Option<&[f32]>,
    corners: &[Corner],
    win: &mut Span,
    marks: &[(f32, Color32)],
) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    if !g.has_pos() {
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Este jogo não informou a posição do carro",
            FontId::proportional(13.0),
            INK2,
        );
        return;
    }
    let p = ui.painter().with_clip_rect(rect);
    let zoomed = win.to - win.from < g.len * 0.98;
    let (a, b) = if zoomed {
        (g.idx(win.from), g.idx(win.to))
    } else {
        (0, g.n() - 1)
    };
    let mut bb = Rect::NOTHING;
    for q in &g.pos[a..=b] {
        bb.extend_with(pos2(q[0], q[2]));
    }
    let inner = rect.shrink(26.0);
    let k = (inner.width() / bb.width().max(1.0)).min(inner.height() / bb.height().max(1.0));
    let to = |q: [f32; 3]| inner.center() + (pos2(q[0], q[2]) - bb.center()) * k;

    let step = (g.n() / 900).max(1);
    let mut path: Vec<Pos2> = g.pos.iter().step_by(step).map(|q| to(*q)).collect();
    path.push(to(g.pos[0]));
    p.add(Shape::line(path, Stroke::new(9.0, RAISED)));
    let w = (40.0 / g.ds) as usize;
    for i in (0..g.n() - step).step_by(step) {
        let c = match delta {
            None => INK2,
            Some(d) => {
                // Perda por metro numa janela de 80 m; satura em 1 s a cada 500 m.
                let (l, r) = (i.saturating_sub(w), (i + w).min(d.len() - 1));
                let s = ((d[r] - d[l]) / ((r - l) as f32 * g.ds) * 500.0).clamp(-1.0, 1.0);
                let mid = Rgba::from(Color32::from_rgb(0x60, 0x60, 0x60));
                let end = Rgba::from(if s > 0.0 { BAD } else { GAIN });
                Color32::from(mid * (1.0 - s.abs()) + end * s.abs())
            }
        };
        p.line_segment([to(g.pos[i]), to(g.pos[i + step])], Stroke::new(4.0, c));
    }
    let (s0, s1) = (to(g.pos[0]), to(g.pos[(6.0 / g.ds) as usize + 1]));
    let nrm = (s1 - s0).normalized().rot90() * 9.0;
    p.line_segment([s0 - nrm, s0 + nrm], Stroke::new(3.0, INK));
    let c0 = inner.center();
    for c in corners {
        let q = to(g.pos[c.apex]);
        // Rótulo do lado de fora da curva.
        let n = g.n() - 1;
        let dir = to(g.pos[(c.apex + 5).min(n)]) - to(g.pos[c.apex.saturating_sub(5)]);
        let out = if dir.length() > 0.01 {
            dir.normalized().rot90() * if c.right { 1.0 } else { -1.0 }
        } else {
            (q - c0).normalized()
        };
        p.text(
            q + out * 17.0,
            Align2::CENTER_CENTER,
            &c.name,
            FontId::proportional(11.0),
            INK,
        );
    }
    for (d, color) in marks {
        p.circle(to(g.pos[g.idx(*d)]), 6.0, *color, Stroke::new(2.0, PAGE));
    }
    if let Some(m) = resp.hover_pos() {
        let near = (0..g.n())
            .step_by(step)
            .min_by(|a, b| to(g.pos[*a]).distance_sq(m).total_cmp(&to(g.pos[*b]).distance_sq(m)));
        if let Some(i) = near.filter(|i| to(g.pos[*i]).distance(m) < 30.0) {
            win.cursor = Some(g.dist(i));
        }
    }
}

/// Barra de pedal vertical ou horizontal, sem animação: precisa refletir o instante.
pub fn meter(p: &Painter, r: Rect, v: f32, color: Color32) {
    p.rect_filled(r, 3, RAISED);
    let v = v.clamp(0.0, 1.0);
    let f = if r.width() > r.height() {
        Rect::from_min_size(r.min, vec2(r.width() * v, r.height()))
    } else {
        Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * v), r.max)
    };
    p.rect_filled(f, 3, color);
}
