//! Gráficos em SVG, todos no mesmo cursor de distância.

use crate::state::Pair;
use crate::ui::*;
use dioxus::prelude::*;
use sra_core::analysis::Grid;
use sra_core::model::*;
use std::fmt::Write;

/// Largura em pixels de um elemento, atualizada quando ele muda de tamanho.
pub fn use_width(first: f64) -> (Signal<f64>, impl FnMut(Event<ResizeData>) + Clone) {
    let mut w = use_signal(|| first);
    let measure = move |e: Event<ResizeData>| {
        if let Ok(s) = e.get_content_box_size()
            && s.width > 1.0
            && (s.width - *w.peek()).abs() > 0.5
        {
            w.set(s.width);
        }
    };
    (w, measure)
}

pub fn path(points: impl IntoIterator<Item = (f64, f64)>) -> String {
    let mut s = String::new();
    for (i, (x, y)) in points.into_iter().enumerate() {
        let _ = write!(s, "{}{x:.1} {y:.1}", if i == 0 { "M" } else { "L" });
    }
    s
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Delta,
    Speed,
    Throttle,
    Brake,
    Steer,
    Gear,
}

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Delta,
        Kind::Speed,
        Kind::Throttle,
        Kind::Brake,
        Kind::Steer,
        Kind::Gear,
    ];

    fn label(self) -> (&'static str, &'static str, f64) {
        match self {
            Kind::Delta => ("Diferença", "s", 96.0),
            Kind::Speed => ("Velocidade", "km/h", 150.0),
            Kind::Throttle => ("Acelerador", "%", 76.0),
            Kind::Brake => ("Freio", "%", 76.0),
            Kind::Steer => ("Volante", "%", 76.0),
            Kind::Gear => ("Marcha", "", 70.0),
        }
    }

    fn at(self, g: &Grid, i: usize) -> f32 {
        match self {
            Kind::Delta => 0.0,
            Kind::Speed => g.speed[i],
            Kind::Throttle => g.throttle[i] * 100.0,
            Kind::Brake => g.brake[i] * 100.0,
            Kind::Steer => g.steer[i] * 100.0,
            Kind::Gear => g.gear[i] as f32,
        }
    }

    fn text(self, v: f32) -> String {
        match self {
            Kind::Delta => format!("{v:+.3}"),
            // `+ 0.0` tira o sinal do zero negativo.
            _ => format!("{:.0}", v.round() + 0.0),
        }
    }
}

const LEFT: f64 = 44.0;

/// Os gráficos de um trecho. `focus` marca onde se perde mais tempo. Arrastar amplia uma parte.
#[component]
pub fn Charts(pair: Pair, span: (f32, f32), focus: Option<(f32, f32)>, cursor: Signal<f32>) -> Element {
    let (w, measure) = use_width(700.0);
    let mut zoom = use_signal(|| None::<(f32, f32)>);
    let drag = use_signal(|| None::<f32>);
    let base = span.0;
    let span = zoom().unwrap_or(span);
    let pedals = pair.cmp.reference.has_pedals();
    let kinds = Kind::ALL
        .into_iter()
        .filter(move |k| pedals || matches!(k, Kind::Delta | Kind::Speed));
    rsx! {
        div { class: "relative flex flex-col gap-5", onresize: measure,
            if zoom().is_some() {
                Button {
                    variant: ButtonVariant::Outline,
                    size: ButtonSize::Sm,
                    class: "absolute -top-14 right-0",
                    onclick: move |_| zoom.set(None),
                    "Ver o trecho todo"
                }
            }
            for k in kinds {
                Chart { key: "{k.label().0}", pair: pair.clone(), kind: k, span, base, focus, cursor, zoom, drag, w: w() }
            }
            if !pedals {
                p { class: "text-sm text-muted-foreground",
                    "O jogo não publica os pedais deste rival: só velocidade e traçado são comparáveis."
                }
            }
        }
    }
}

#[component]
fn Chart(
    pair: Pair,
    kind: Kind,
    span: (f32, f32),
    base: f32,
    focus: Option<(f32, f32)>,
    cursor: Signal<f32>,
    zoom: Signal<Option<(f32, f32)>>,
    drag: Signal<Option<f32>>,
    w: f64,
) -> Element {
    let (mut cursor, mut zoom, mut drag) = (cursor, zoom, drag);
    let (title, unit, h) = kind.label();
    let plot = (w - LEFT).max(50.0);
    let at = move |e: &Event<MouseData>| {
        let x = (e.element_coordinates().x / plot).clamp(0.0, 1.0) as f32;
        span.0 + x * (span.1 - span.0)
    };
    let mut finish = move || {
        if let Some(from) = drag.write().take() {
            let to = *cursor.peek();
            // Menos que isso é um clique, não uma seleção.
            if (to - from).abs() > ((span.1 - span.0) * 0.02).max(10.0) {
                zoom.set(Some((from.min(to), from.max(to))));
            }
        }
    };
    rsx! {
        div { "data-chart": "{title}",
            div { class: "mb-1.5 flex items-baseline gap-2 text-sm",
                span { class: "font-medium", "{title}" }
                span { class: "text-xs text-muted-foreground", "{unit}" }
                Readout { pair: pair.clone(), kind, base, cursor }
            }
            div { class: "relative", style: "height:{h}px",
                Lines { pair, kind, span, base, focus, w, h }
                div {
                    class: "absolute inset-y-0 right-0 cursor-crosshair overflow-hidden select-none",
                    style: "left:{LEFT}px",
                    onmousemove: move |e| cursor.set(at(&e)),
                    onmousedown: move |e| {
                        cursor.set(at(&e));
                        drag.set(Some(at(&e)));
                    },
                    onmouseup: move |_| finish(),
                    onmouseleave: move |_| finish(),
                    ondoubleclick: move |_| zoom.set(None),
                    Line { cursor, drag, span }
                }
            }
        }
    }
}

/// Linha vertical do cursor: separada para o resto do gráfico não ser refeito.
#[component]
fn Line(cursor: Signal<f32>, drag: Signal<Option<f32>>, span: (f32, f32)) -> Element {
    let at = |d: f32| (d - span.0) / (span.1 - span.0).max(1.0) * 100.0;
    let x = at(cursor());
    rsx! {
        if let Some(from) = drag().map(at) {
            div { class: "pointer-events-none absolute inset-y-0 bg-foreground/15", style: "left:{from.min(x):.2}%;width:{(from - x).abs():.2}%" }
        }
        div { class: "pointer-events-none absolute inset-y-0 w-px bg-foreground/70", style: "left:{x:.2}%" }
    }
}

#[component]
fn Readout(pair: Pair, kind: Kind, base: f32, cursor: Signal<f32>) -> Element {
    let c = &pair.cmp;
    let i = c.reference.idx(cursor());
    if kind == Kind::Delta {
        let v = c.delta[i] - c.delta[c.reference.idx(base)];
        return rsx! {
            span { class: "ml-auto font-medium tabular-nums", "{kind.text(v)}" }
        };
    }
    let (m, r) = (kind.at(&c.mine, i), kind.at(&c.reference, i));
    rsx! {
        span { class: "ml-auto flex items-center gap-1.5 tabular-nums",
            i { class: "size-2 rounded-full bg-mine" }
            "{kind.text(m)}"
            i { class: "ml-2 size-2 rounded-full bg-reference" }
            "{kind.text(r)}"
        }
    }
}

/// De 2 a 5 valores redondos dentro da faixa.
pub fn ticks(lo: f32, hi: f32, max: usize) -> Vec<f32> {
    let raw = (hi - lo).max(1e-4) / max as f32;
    let mag = 10f32.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .map(|m| m * mag)
        .into_iter()
        .find(|s| *s >= raw)
        .unwrap_or(mag * 10.0);
    let first = (lo / step).ceil() as i32;
    (first..).map(|i| i as f32 * step).take_while(|v| *v <= hi).collect()
}

#[component]
fn Lines(pair: Pair, kind: Kind, span: (f32, f32), base: f32, focus: Option<(f32, f32)>, w: f64, h: f64) -> Element {
    let c = &pair.cmp;
    let r = &c.reference;
    let (a, b) = (r.idx(span.0), r.idx(span.1).max(r.idx(span.0) + 1));
    let base = c.delta[r.idx(base)];
    let mine = |i: usize| match kind {
        Kind::Delta => c.delta[i] - base,
        k => k.at(&c.mine, i),
    };
    let refer = |i: usize| kind.at(r, i);
    let (mut lo, mut hi) = (a..=b).fold((f32::MAX, f32::MIN), |(lo, hi), i| {
        (lo.min(mine(i)).min(refer(i)), hi.max(mine(i)).max(refer(i)))
    });
    match kind {
        Kind::Throttle | Kind::Brake => (lo, hi) = (-3.0, 103.0),
        Kind::Gear => (lo, hi) = (lo - 0.5, hi + 0.5),
        _ => {
            let pad = ((hi - lo) * 0.08).max(if kind == Kind::Delta { 0.02 } else { 1.0 });
            (lo, hi) = (lo - pad, hi + pad);
        }
    }
    let plot = w - LEFT;
    let x = |d: f32| LEFT + ((d - span.0) / (span.1 - span.0)) as f64 * plot;
    let y = |v: f32| h - ((v - lo) / (hi - lo)) as f64 * h;
    let step = ((b - a) / (plot as usize).max(100)).max(1);
    let line = |f: &dyn Fn(usize) -> f32| path((a..=b).step_by(step).map(|i| (x(r.dist(i)), y(f(i)))));
    let (m, rr) = (line(&mine), line(&refer));
    let area = (kind == Kind::Delta).then(|| format!("{m}L{:.1} {:.1}L{LEFT} {:.1}Z", w, y(0.0), y(0.0)));
    let marks = match kind {
        Kind::Throttle | Kind::Brake => vec![0.0, 50.0, 100.0],
        Kind::Gear => ticks(lo, hi, 4).into_iter().filter(|v| v.fract() == 0.0).collect(),
        _ => ticks(lo, hi, if h > 100.0 { 5 } else { 3 }),
    };
    // Na volta inteira, uma divisa fina em cada curva.
    let corners = c.corners.iter().filter(|k| k.seg.0 > a && k.seg.0 < b);
    rsx! {
        svg { class: "absolute inset-0 overflow-visible", width: "{w}", height: "{h}",
            if let Some((p, q)) = focus.map(|(p, q)| (p.max(span.0), q.min(span.1))).filter(|(p, q)| p < q) {
                rect { x: "{x(p):.1}", y: "0", width: "{(x(q) - x(p)).max(1.0):.1}", height: "{h}", fill: "var(--destructive)", opacity: "0.12" }
            }
            for v in marks {
                line { x1: "{LEFT}", x2: "{w}", y1: "{y(v):.1}", y2: "{y(v):.1}", stroke: "var(--grid)" }
                text {
                    x: "{LEFT - 8.0}",
                    y: "{y(v) + 4.0:.1}",
                    text_anchor: "end",
                    font_size: "11",
                    fill: "var(--muted-foreground)",
                    if kind == Kind::Delta { "{v:+.2}" } else { "{v:.0}" }
                }
            }
            for k in corners {
                line { x1: "{x(r.dist(k.seg.0)):.1}", x2: "{x(r.dist(k.seg.0)):.1}", y1: "0", y2: "{h}", stroke: "var(--grid)" }
            }
            if let Some(d) = area {
                path { d: "{d}", fill: "var(--mine)", opacity: "0.15" }
            } else {
                path { d: "{rr}", fill: "none", stroke: "var(--reference)", stroke_width: "2", stroke_linejoin: "round" }
            }
            path { d: "{m}", fill: "none", stroke: "var(--mine)", stroke_width: "2", stroke_linejoin: "round" }
        }
    }
}

/// Evolução dos tempos da sessão, com a referência tracejada. Clicar escolhe a volta.
#[component]
pub fn LapTimes(laps: Vec<LapMeta>, mine: i64, reference: f32, on_pick: EventHandler<i64>) -> Element {
    let (w, measure) = use_width(480.0);
    let w = w();
    const H: f64 = 150.0;
    const L: f64 = 62.0;
    let good = laps.iter().filter(|m| !m.pit).map(|m| m.time);
    let best = good.fold(f32::INFINITY, f32::min);
    let best = if best.is_finite() { best } else { laps[0].time };
    // Uma volta de boxes ou com rodada não pode achatar as outras: ela encosta no topo.
    let top = laps.iter().map(|m| m.time).fold(best, f32::max).min(best * 1.08);
    let (lo, hi) = (best.min(reference), top.max(reference));
    let pad = ((hi - lo) * 0.12).max(0.15);
    let (lo, hi) = (lo - pad, hi + pad);
    let y = |t: f32| H - 8.0 - ((t.min(top + pad * 0.5) - lo) / (hi - lo)) as f64 * (H - 16.0);
    let step = (w - L - 24.0) / (laps.len().max(2) - 1) as f64;
    let at: Vec<(f64, f64)> = laps
        .iter()
        .enumerate()
        .map(|(i, m)| (L + 12.0 + i as f64 * step, y(m.time)))
        .collect();
    rsx! {
        div { onresize: measure,
            svg { width: "{w}", height: "{H + 20.0}", class: "block overflow-visible",
                for t in ticks(lo, hi, 4) {
                    line { x1: "{L}", x2: "{w}", y1: "{y(t):.1}", y2: "{y(t):.1}", stroke: "var(--grid)" }
                    text { x: "{L - 8.0}", y: "{y(t) + 4.0:.1}", text_anchor: "end", font_size: "11", fill: "var(--muted-foreground)", {fmt_time(t).trim_end_matches("00").to_string()} }
                }
                line { x1: "{L}", x2: "{w}", y1: "{y(reference):.1}", y2: "{y(reference):.1}", stroke: "var(--reference)", stroke_width: "2", stroke_dasharray: "5 5" }
                path { d: "{path(at.iter().copied())}", fill: "none", stroke: "var(--mine)", stroke_width: "2", opacity: "0.5" }
                for ((x , y) , m) in at.iter().copied().zip(laps.iter().cloned()) {
                    g { key: "{m.id}", class: "cursor-pointer", onclick: move |_| on_pick.call(m.id),
                        circle { cx: "{x:.1}", cy: "{y:.1}", r: "15", fill: "transparent" }
                        if m.id == mine {
                            circle { cx: "{x:.1}", cy: "{y:.1}", r: "9", fill: "var(--mine)", opacity: "0.3" }
                        }
                        circle {
                            cx: "{x:.1}",
                            cy: "{y:.1}",
                            r: "5",
                            fill: if m.clean() { "var(--mine)" } else { "var(--card)" },
                            stroke: "var(--mine)",
                            stroke_width: "2",
                        }
                        text { x: "{x:.1}", y: "{H + 14.0}", text_anchor: "middle", font_size: "11", fill: "var(--muted-foreground)", "{m.lap_number}" }
                        title { "Volta {m.lap_number}: {fmt_time(m.time)}" }
                    }
                }
            }
        }
    }
}
