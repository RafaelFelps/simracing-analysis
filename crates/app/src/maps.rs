//! Mapas da pista em SVG.

use crate::charts::{path, use_width};
use crate::state::{Pair, Same, Track};
use dioxus::prelude::*;
use sra_core::guides::TrackGuide;

type P = (f64, f64);

/// Encaixa os pontos no retângulo, sem distorcer.
struct Fit {
    k: f64,
    from: P,
    to: P,
}

impl Fit {
    fn new(points: impl Iterator<Item = [f32; 2]>, w: f64, h: f64, margin: P) -> Fit {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in points {
            let (x, y) = (p[0] as f64, p[1] as f64);
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
        let k = ((w - 2.0 * margin.0) / (b[2] - b[0]).max(1.0)).min((h - 2.0 * margin.1) / (b[3] - b[1]).max(1.0));
        Fit {
            k: k.max(0.001),
            from: ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0),
            to: (w / 2.0, h / 2.0),
        }
    }

    fn at(&self, p: [f32; 2]) -> P {
        (
            self.to.0 + (p[0] as f64 - self.from.0) * self.k,
            self.to.1 + (p[1] as f64 - self.from.1) * self.k,
        )
    }
}

fn dist(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Para cada ponto, o lugar mais livre em volta: longe da pista, das bordas e dos outros rótulos.
/// `half` é metade da largura e da altura do rótulo.
fn place(spots: &[P], road: &[P], half: P, size: P) -> Vec<P> {
    let mut out: Vec<P> = Vec::new();
    for &s in spots {
        let near: Vec<P> = road.iter().filter(|q| dist(**q, s) < 90.0).copied().collect();
        let free = |q: P| {
            let gap = |o: P, pad: P| {
                let d = ((o.0 - q.0).abs() - half.0 - pad.0).max((o.1 - q.1).abs() - half.1 - pad.1);
                d.min(3.0)
            };
            let track = near.iter().map(|r| gap(*r, (6.0, 6.0))).fold(3.0, f64::min);
            let others = out.iter().map(|o| gap(*o, half)).fold(3.0, f64::min);
            let edge = [q.0 - half.0, size.0 - q.0 - half.0, q.1 - half.1, size.1 - q.1 - half.1];
            let edge = edge.into_iter().fold(3.0, f64::min);
            track + others * 1.5 + edge * 3.0 - dist(q, s) * 0.12
        };
        let best = (0..96)
            .map(|i| {
                let a = (i % 24) as f64 * std::f64::consts::TAU / 24.0;
                let ring = 14.0 + (i / 24) as f64 * 11.0;
                (s.0 + a.cos() * (ring + half.0), s.1 + a.sin() * (ring + half.1))
            })
            .max_by(|a, b| free(*a).total_cmp(&free(*b)));
        out.push(best.unwrap_or(s));
    }
    out
}

pub fn gap_var(d: f32) -> &'static str {
    match d {
        d if d.abs() < 0.0005 => "var(--muted-foreground)",
        d if d < 0.0 => "var(--success)",
        _ => "var(--destructive)",
    }
}

/// A pista com as curvas numeradas; com `losses`, cada trecho ganha a cor do tempo perdido.
#[component]
pub fn CircuitMap(
    track: Same<Track>,
    #[props(default)] losses: Option<Vec<f32>>,
    #[props(default)] selected: Option<usize>,
    h: f64,
    on_pick: EventHandler<usize>,
) -> Element {
    let (w, measure) = use_width(600.0);
    let w = w();
    if track.pos.is_empty() {
        return rsx! {
            p { class: "py-10 text-center text-sm text-muted-foreground", "Este jogo não informou a posição do carro." }
        };
    }
    let big = losses.is_some();
    let margin = if big { (76.0, 40.0) } else { (30.0, 28.0) };
    let fit = Fit::new(track.pos.iter().copied(), w, h, margin);
    let n = track.pos.len();
    let step = (n / 700).max(1);
    let road: Vec<P> = track.pos.iter().step_by(step).map(|p| fit.at(*p)).collect();
    let line = path(road.iter().copied()) + "Z";
    let cut = |a: usize, b: usize| path((a..=b.min(n - 1)).step_by(step).map(|i| fit.at(track.pos[i])));
    let spots: Vec<P> = track.corners.iter().map(|c| fit.at(track.pos[c.apex])).collect();
    let half = if big { (34.0, 11.0) } else { (9.0, 9.0) };
    let labels = place(&spots, &road, half, (w, h));
    let worst = losses.iter().flatten().fold(0.05f32, |a, l| a.max(l.abs()));
    let wide = if big { 12.0 } else { 8.0 };
    let items: Vec<_> = track
        .corners
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let loss = losses.as_ref().and_then(|l| l.get(i)).copied();
            (i, loss, cut(c.seg.0, c.seg.1), spots[i], labels[i], selected == Some(i))
        })
        .collect();
    let (s, t) = (fit.at(track.pos[0]), fit.at(track.pos[(n / 200).max(1).min(n - 1)]));
    let len = dist(s, t).max(0.1);
    let across = ((t.1 - s.1) / len * wide, -(t.0 - s.0) / len * wide);
    rsx! {
        div { onresize: measure,
            svg { width: "{w}", height: "{h}", class: "block",
                path { d: "{line}", fill: "none", stroke: "var(--road)", stroke_width: "{wide}", stroke_linejoin: "round" }
                for (i , loss , d , _ , _ , on) in items.iter().cloned() {
                    if on {
                        path { key: "s{i}", d: "{d}", fill: "none", stroke: "var(--mine)", stroke_width: "{wide}", stroke_linecap: "round", stroke_linejoin: "round" }
                    } else if let Some(l) = loss.filter(|l| l.abs() > 0.02) {
                        path {
                            key: "s{i}",
                            d: "{d}",
                            fill: "none",
                            stroke: "{gap_var(l)}",
                            stroke_width: "{wide - 4.0}",
                            stroke_linejoin: "round",
                            opacity: "{0.35 + 0.65 * (l.abs() / worst)}",
                        }
                    }
                }
                line {
                    x1: "{s.0 - across.0:.1}",
                    y1: "{s.1 - across.1:.1}",
                    x2: "{s.0 + across.0:.1}",
                    y2: "{s.1 + across.1:.1}",
                    stroke: "var(--foreground)",
                    stroke_width: "3",
                }
                for (i , loss , _ , s , p , on) in items {
                    g { key: "l{i}", class: "group cursor-pointer", onclick: move |_| on_pick.call(i),
                        line { x1: "{s.0:.1}", y1: "{s.1:.1}", x2: "{p.0:.1}", y2: "{p.1:.1}", stroke: "var(--muted-foreground)", opacity: "0.5" }
                        rect {
                            x: "{p.0 - half.0:.1}",
                            y: "{p.1 - half.1:.1}",
                            width: "{half.0 * 2.0}",
                            height: "{half.1 * 2.0}",
                            rx: "{half.1}",
                            class: if on { "fill-mine" } else { "fill-secondary group-hover:fill-accent transition-colors" },
                            stroke: "var(--border)",
                        }
                        text {
                            x: if big { "{p.0 - 22.0:.1}" } else { "{p.0:.1}" },
                            y: "{p.1 + 4.0:.1}",
                            text_anchor: "middle",
                            font_size: "11.5",
                            font_weight: "600",
                            fill: if on { "var(--primary-foreground)" } else { "var(--foreground)" },
                            "{i + 1}"
                        }
                        if let Some(l) = loss {
                            text {
                                x: "{p.0 + 28.0:.1}",
                                y: "{p.1 + 4.0:.1}",
                                text_anchor: "end",
                                font_size: "11.5",
                                font_weight: "500",
                                fill: "{gap_var(l)}",
                                "{l:+.2}"
                            }
                        }
                    }
                }
            }
        }
    }
}

/// O traçado das duas voltas em um trecho, com os carros no ponto do cursor.
/// `ghost` é onde a referência está no mesmo instante.
#[component]
pub fn LineMap(pair: Pair, span: (f32, f32), cursor: Signal<f32>, ghost: Memo<f32>, h: f64) -> Element {
    let (w, measure) = use_width(380.0);
    let (m, r) = (&pair.cmp.mine, &pair.cmp.reference);
    if !m.has_pos() || !r.has_pos() {
        return rsx! {
            p { class: "py-10 text-center text-sm text-muted-foreground", "Sem a posição do carro nesta volta." }
        };
    }
    rsx! {
        div { class: "relative overflow-hidden rounded-lg bg-background/60", style: "height:{h}px", onresize: measure,
            LineShape { pair: pair.clone(), span, w: w(), h }
            Cars { pair, span, cursor, ghost, w: w(), h }
        }
    }
}

fn corner_fit(p: &Pair, span: (f32, f32), w: f64, h: f64) -> Fit {
    let (m, r) = (&p.cmp.mine, &p.cmp.reference);
    let points = [m, r]
        .into_iter()
        .flat_map(|g| g.pos[g.idx(span.0)..=g.idx(span.1)].iter());
    Fit::new(points.map(|q| [q[0], q[2]]), w, h, (24.0, 24.0))
}

#[component]
fn LineShape(pair: Pair, span: (f32, f32), w: f64, h: f64) -> Element {
    let fit = corner_fit(&pair, span, w, h);
    let (m, r) = (&pair.cmp.mine, &pair.cmp.reference);
    let line = |g: &sra_core::analysis::Grid, extra: f32| {
        let (a, b) = (g.idx(span.0 - extra), g.idx(span.1 + extra));
        let step = ((b - a) / 900).max(1);
        path(g.pos[a..=b].iter().step_by(step).map(|q| fit.at([q[0], q[2]])))
    };
    // Largura aproximada: os jogos não publicam as bordas da pista.
    let road = (12.0 * fit.k).max(9.0);
    let wide = line(r, 80.0);
    rsx! {
        svg { class: "absolute inset-0", width: "{w}", height: "{h}",
            path { d: "{wide}", fill: "none", stroke: "var(--road)", stroke_width: "{road + 3.0}", stroke_linejoin: "round" }
            path { d: "{wide}", fill: "none", stroke: "var(--secondary)", stroke_width: "{road}", stroke_linejoin: "round" }
            path { d: "{line(r, 0.0)}", fill: "none", stroke: "var(--reference)", stroke_width: "2.5", stroke_linejoin: "round" }
            path { d: "{line(m, 0.0)}", fill: "none", stroke: "var(--mine)", stroke_width: "2.5", stroke_linejoin: "round" }
        }
    }
}

#[component]
fn Cars(pair: Pair, span: (f32, f32), cursor: Signal<f32>, ghost: Memo<f32>, w: f64, h: f64) -> Element {
    let fit = corner_fit(&pair, span, w, h);
    let at = |g: &sra_core::analysis::Grid, d: f32| {
        let q = g.pos[g.idx(d)];
        fit.at([q[0], q[2]])
    };
    let (r, m) = (at(&pair.cmp.reference, ghost()), at(&pair.cmp.mine, cursor()));
    rsx! {
        svg { class: "pointer-events-none absolute inset-0", width: "{w}", height: "{h}",
            for (p , color) in [(r, "var(--reference)"), (m, "var(--mine)")] {
                circle { cx: "{p.0:.1}", cy: "{p.1:.1}", r: "7", fill: "{color}", stroke: "var(--background)", stroke_width: "2" }
            }
        }
    }
}

pub fn pace_var(pace: &str) -> &'static str {
    match pace {
        "lenta" => "var(--destructive)",
        "média" => "oklch(0.8 0.15 80)",
        _ => "var(--success)",
    }
}

/// O traçado do guia, com as curvas numeradas na cor do ritmo.
#[component]
pub fn GuideMapView(id: String, hot: Signal<Option<usize>>, h: f64, on_pick: EventHandler<usize>) -> Element {
    let (w, measure) = use_width(480.0);
    let w = w();
    let mut hot = hot;
    let guide: Option<&'static TrackGuide> = sra_core::guides::all().iter().find(|g| g.id == id);
    let Some((g, m)) = guide.and_then(|g| Some((g, g.map.as_ref()?))) else {
        return rsx! {};
    };
    let fit = Fit::new(m.points.iter().copied(), w, h, (36.0, 32.0));
    let road: Vec<P> = m.points.iter().map(|p| fit.at(*p)).collect();
    let line = path(road.iter().copied()) + "Z";
    // Os pontos do guia são espaçados: preenche os vãos para o rótulo não cair na pista.
    let dense: Vec<P> = (0..road.len())
        .flat_map(|i| {
            let (a, b) = (road[i], road[(i + 1) % road.len()]);
            let k = (dist(a, b) / 6.0).ceil().max(1.0) as usize;
            (0..k).map(move |j| {
                let t = j as f64 / k as f64;
                (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
            })
        })
        .collect();
    let marks: Vec<(usize, P)> = m
        .marks
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((i, fit.at((*p)?))))
        .collect();
    let spots: Vec<P> = marks.iter().map(|x| x.1).collect();
    let labels = place(&spots, &dense, (10.0, 10.0), (w, h));
    let items: Vec<_> = marks
        .into_iter()
        .zip(labels)
        .map(|((i, s), p)| (i, s, p, &g.corners[i]))
        .collect();
    let start = m.starts_at_line.then(|| {
        let (a, b) = (road[0], road[1]);
        let l = dist(a, b).max(0.1);
        let v = ((b.1 - a.1) / l * 9.0, -(b.0 - a.0) / l * 9.0);
        (a, v)
    });
    rsx! {
        div { onresize: measure,
            svg { width: "{w}", height: "{h}", class: "block",
                path { d: "{line}", fill: "none", stroke: "var(--road)", stroke_width: "7", stroke_linejoin: "round" }
                path { d: "{line}", fill: "none", stroke: "var(--muted-foreground)", stroke_width: "1.5", stroke_linejoin: "round" }
                if let Some((a , v)) = start {
                    line { x1: "{a.0 - v.0:.1}", y1: "{a.1 - v.1:.1}", x2: "{a.0 + v.0:.1}", y2: "{a.1 + v.1:.1}", stroke: "var(--foreground)", stroke_width: "3" }
                }
                for (i , s , p , c) in items {
                    g {
                        key: "{i}",
                        class: "cursor-pointer",
                        onmouseenter: move |_| hot.set(Some(i)),
                        onmouseleave: move |_| hot.set(None),
                        onclick: move |_| on_pick.call(i),
                        line { x1: "{s.0:.1}", y1: "{s.1:.1}", x2: "{p.0:.1}", y2: "{p.1:.1}", stroke: "var(--muted-foreground)", opacity: "0.6" }
                        circle { cx: "{s.0:.1}", cy: "{s.1:.1}", r: "3.5", fill: "{pace_var(c.pace)}" }
                        circle {
                            cx: "{p.0:.1}",
                            cy: "{p.1:.1}",
                            r: "11",
                            fill: if hot() == Some(i) { "{pace_var(c.pace)}" } else { "var(--secondary)" },
                            stroke: "{pace_var(c.pace)}",
                            stroke_width: "1.5",
                        }
                        text {
                            x: "{p.0:.1}",
                            y: "{p.1 + 4.0:.1}",
                            text_anchor: "middle",
                            font_size: "11.5",
                            font_weight: "600",
                            fill: if hot() == Some(i) { "var(--background)" } else { "var(--foreground)" },
                            "{c.number}"
                        }
                        title { "{c.name}" }
                    }
                }
            }
        }
    }
}
