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
    /// Limites da navegação: a volta inteira ou uma curva.
    lo: f32,
    hi: f32,
}

impl Span {
    pub fn full(len: f32) -> Self {
        Span::range(0.0, len)
    }

    pub fn limits(&self) -> (f32, f32) {
        (self.lo, self.hi)
    }

    pub fn range(lo: f32, hi: f32) -> Self {
        Span {
            from: lo,
            to: hi,
            cursor: None,
            lo,
            hi,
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
    /// Trecho destacado: onde a curva mais perde tempo.
    pub focus: Option<(f32, f32)>,
    pub series: &'a [Series<'a>],
}

const LEFT: f32 = 46.0;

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
    pub fn show(&self, ui: &mut Ui, ds: f32, corners: &[Corner], win: &mut Span) {
        let (outer, resp) =
            ui.allocate_exact_size(vec2(ui.available_width(), self.height + 36.0), Sense::click_and_drag());
        let plot = Rect::from_min_max(outer.min + vec2(LEFT, 20.0), outer.max - vec2(0.0, 16.0));
        let p = ui.painter().with_clip_rect(outer);
        navigate(ui, &resp, plot, win);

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
        for m in ticks(0.0, win.to - win.lo, 8.0) {
            let cx = x(win.lo + m);
            if cx >= plot.left() - 0.5 {
                let at = pos2(cx.min(plot.right() - 14.0), plot.bottom() + 9.0);
                p.text(at, Align2::CENTER_CENTER, format!("{m:.0} m"), font.clone(), INK2);
            }
        }
        let area = p.with_clip_rect(plot);
        if let Some((a, b)) = self.focus {
            let zone = Rect::from_x_y_ranges(x(a)..=x(b), plot.y_range());
            area.rect_filled(zone, 0, BAD.gamma_multiply(0.16));
        }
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

/// Ctrl + roda = zoom, arrastar = mover, duplo clique = trecho inteiro.
fn navigate(ui: &Ui, resp: &Response, plot: Rect, win: &mut Span) {
    let (lo, hi) = (win.lo, win.hi);
    let len = hi - lo;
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
            win.from = (d - f * s).clamp(lo, hi - s);
            win.to = win.from + s;
        }
    }
    if resp.dragged() {
        let s = win.to - win.from;
        win.from = (win.from - resp.drag_delta().x / plot.width() * s).clamp(lo, hi - s);
        win.to = win.from + s;
    }
    if resp.double_clicked() {
        (win.from, win.to) = (lo, hi);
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

/// Mapa da pista com o nome das curvas.
pub fn track_map(ui: &mut Ui, size: Vec2, g: &Grid, corners: &[Corner], win: &mut Span, marks: &[(f32, Color32)]) {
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
    for i in (0..g.n() - step).step_by(step) {
        p.line_segment([to(g.pos[i]), to(g.pos[i + step])], Stroke::new(4.0, INK2));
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

/// Circuito com as curvas numeradas e o tempo de cada uma. Devolve a curva clicada.
pub fn circuit_map(
    ui: &mut Ui,
    size: Vec2,
    g: &Grid,
    corners: &[Corner],
    losses: Option<&[f32]>,
    selected: Option<usize>,
) -> Option<usize> {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter().with_clip_rect(rect);
    if !g.has_pos() {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Este jogo não informou a posição do carro",
            FontId::proportional(13.0),
            INK2,
        );
        return None;
    }
    let mut bb = Rect::NOTHING;
    g.pos.iter().for_each(|q| bb.extend_with(pos2(q[0], q[2])));
    let big = losses.is_some();
    let inner = rect.shrink2(if big { vec2(84.0, 44.0) } else { vec2(26.0, 24.0) });
    let k = (inner.width() / bb.width().max(1.0)).min(inner.height() / bb.height().max(1.0));
    let to = |q: [f32; 3]| inner.center() + (pos2(q[0], q[2]) - bb.center()) * k;
    let step = (g.n() / 700).max(1);
    let mut path: Vec<Pos2> = g.pos.iter().step_by(step).map(|q| to(*q)).collect();
    path.push(to(g.pos[0]));
    let width = if big { 14.0 } else { 8.0 };
    p.add(Shape::line(path.clone(), Stroke::new(width, MINE)));
    p.add(Shape::line(path.clone(), Stroke::new(width - 5.0, AXIS)));

    let normal = |i: usize| {
        let d = to(g.pos[(i + 5).min(g.n() - 1)]) - to(g.pos[i.saturating_sub(5)]);
        if d.length() > 0.01 {
            d.normalized().rot90()
        } else {
            vec2(0.0, 1.0)
        }
    };
    for c in corners {
        let (q, n) = (to(g.pos[c.seg.0]), normal(c.seg.0) * width * 0.5);
        p.line_segment([q - n, q + n], Stroke::new(3.0, INK));
    }

    let radius = if big { 11.0 } else { 8.0 };
    let font = FontId::proportional(14.0);
    let mut taken: Vec<Rect> = Vec::new();
    let mut clicked = None;
    for (i, c) in corners.iter().enumerate() {
        let q = to(g.pos[c.apex]);
        let out = normal(c.apex) * if c.right { 1.0 } else { -1.0 };
        // O tempo fica ao lado do círculo, à esquerda ou à direita.
        let label = |at: Pos2, left: bool| {
            let r = Rect::from_center_size(at, Vec2::splat(radius * 2.0));
            match (big, left) {
                (false, _) => r,
                (_, true) => Rect::from_min_max(r.min - vec2(52.0, 0.0), r.max),
                _ => Rect::from_min_max(r.min, r.max + vec2(52.0, 0.0)),
            }
        };
        // Escolhe a posição que menos cobre a pista e os outros rótulos.
        let clash = |(at, left): (Pos2, bool)| {
            let r = label(at, left);
            let road = path.iter().filter(|q| r.expand(3.0).contains(**q)).count();
            let others = taken.iter().filter(|t| t.intersects(r)).count();
            road * 4 + others * 60 + if rect.contains_rect(r) { 0 } else { 200 }
        };
        let gap = radius + width;
        let mut options = Vec::new();
        for m in [1.0f32, 1.5, -1.0, 2.1, -1.5, -2.1, 2.8] {
            for turn in [0.0f32, 0.7, -0.7] {
                let at = q + emath::Rot2::from_angle(turn) * out * gap * m;
                options.extend([(at, out.x * m < -0.3), (at, out.x * m >= -0.3)]);
            }
        }
        let (at, left) = options.into_iter().min_by_key(|o| clash(*o)).unwrap();
        let area = label(at, left);
        taken.push(area);
        let hover = resp.hover_pos().is_some_and(|m| area.expand(3.0).contains(m));
        let loss = losses.map(|l| l[i]);
        let (fill, ink) = match loss {
            Some(l) if l.abs() < 0.0005 => (AXIS, INK),
            Some(l) if l > 0.0 => (BAD, INK),
            Some(_) => (GOOD, INK),
            None if selected == Some(i) => (GOOD, INK),
            None => (INK, PAGE),
        };
        if hover {
            p.circle_filled(at, radius + 4.0, fill.gamma_multiply(0.4));
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if resp.clicked() {
                clicked = Some(i);
            }
        }
        p.circle(at, radius, fill, Stroke::new(1.5, PAGE));
        p.text(
            at,
            Align2::CENTER_CENTER,
            i + 1,
            FontId::proportional(if big { 12.0 } else { 10.0 }),
            ink,
        );
        if let Some(l) = loss {
            let (align, x) = if left {
                (Align2::RIGHT_CENTER, -radius - 5.0)
            } else {
                (Align2::LEFT_CENTER, radius + 5.0)
            };
            p.text(at + vec2(x, 0.0), align, format!("{l:+.3}"), font.clone(), gap_color(l));
        }
    }
    if let Some(c) = selected.and_then(|i| corners.get(i)) {
        let mut b = Rect::NOTHING;
        g.pos[c.seg.0..=c.seg.1].iter().for_each(|q| b.extend_with(to(*q)));
        p.rect_stroke(b.expand(9.0), 2, Stroke::new(2.0, GOOD_TEXT), StrokeKind::Outside);
    }
    clicked
}

/// As duas linhas em um trecho, vistas de cima, com cada carro na sua posição.
pub fn line_map(ui: &mut Ui, size: Vec2, mine: (&Grid, f32), reference: (&Grid, f32), span: (f32, f32)) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter().with_clip_rect(rect);
    if !mine.0.has_pos() || !reference.0.has_pos() {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "Sem a posição do carro nesta volta",
            FontId::proportional(13.0),
            INK2,
        );
        return;
    }
    let cut = |g: &Grid| (g.idx(span.0), g.idx(span.1));
    let mut bb = Rect::NOTHING;
    for g in [mine.0, reference.0] {
        let (a, b) = cut(g);
        g.pos[a..=b].iter().for_each(|q| bb.extend_with(pos2(q[0], q[2])));
    }
    let inner = rect.shrink(22.0);
    let k = (inner.width() / bb.width().max(1.0)).min(inner.height() / bb.height().max(1.0));
    let to = |q: [f32; 3]| inner.center() + (pos2(q[0], q[2]) - bb.center()) * k;
    let trace = |g: &Grid, extra: f32| -> Vec<Pos2> {
        let (a, b) = (g.idx(span.0 - extra), g.idx(span.1 + extra));
        g.pos[a..=b].iter().map(|q| to(*q)).collect()
    };
    // Largura aproximada: os jogos não publicam as bordas da pista.
    let road = (12.0 * k).max(8.0);
    p.add(Shape::line(trace(reference.0, 80.0), Stroke::new(road + 3.0, AXIS)));
    p.add(Shape::line(trace(reference.0, 80.0), Stroke::new(road, RAISED)));
    for ((g, d), color) in [(reference, REF), (mine, MINE)] {
        p.add(Shape::line(trace(g, 0.0), Stroke::new(2.5, color)));
        p.circle(to(g.pos[g.idx(d)]), 6.0, color, Stroke::new(2.0, PAGE));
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
