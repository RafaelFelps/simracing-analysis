//! Uma curva da sessão, ou a volta inteira: linha, 3D, dicas e gráficos no mesmo cursor.

use super::*;
use crate::app::Page;
use crate::charts::*;

pub fn show(app: &mut App, ui: &mut Ui, corner: Option<usize>) {
    if !app.sync_pair() {
        app.page = Page::Session;
        return;
    }
    // Outra referência pode ter outras curvas.
    let n = app.pair.as_ref().unwrap().cmp.corners.len();
    let corner = corner.filter(|_| n > 0).map(|i| i.min(n - 1));
    let name = corner.map_or("Volta inteira".into(), |i| format!("Curva {}", i + 1));
    super::session::top_bar(app, ui, Some(&name));
    if !matches!(app.page, Page::Corner(_)) || !app.sync_pair() {
        return;
    }
    let times = if app.corner_tab == 0 {
        app.corner_times()
    } else {
        Vec::new()
    };
    let laps = app.session.map(|s| app.session_laps(s)).unwrap_or_default();
    let App {
        pair,
        pov,
        corner_tab,
        show_3d,
        ..
    } = app;
    let p = pair.as_mut().unwrap();
    let c = &p.cmp;
    let ds = c.reference.ds;
    let seg = corner.and_then(|i| c.corners.get(i));
    let span = seg.map_or((0.0, c.reference.len), |k| (k.seg.0 as f32 * ds, k.seg.1 as f32 * ds));
    // Outra curva ou outro par de voltas: recomeça do início do trecho.
    if p.window.limits() != span {
        p.window = Span::range(span.0, span.1);
        pov.start(c.mine.time_at(span.0));
    }
    let w = &mut p.window;
    pov.advance(ui, c, span);
    let d = c.mine.dist_at(pov.t);
    w.cursor = Some(d);

    let mut go = None;
    let full = ui.available_size();
    let gap = ui.spacing().item_spacing.x;
    let left = (full.x * 0.34).clamp(330.0, 460.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(left);
            let inner = left - 28.0;
            card(ui, |ui| {
                let h = (full.y * 0.27).max(150.0);
                let ghost = pov.ghost_dist(c, span);
                // Na volta inteira, acompanha o carro.
                let near = if seg.is_some() { span } else { (d - 160.0, d + 160.0) };
                line_map(ui, vec2(inner, h), (&c.mine, d), (&c.reference, ghost), near);
            });
            card(ui, |ui| {
                ui.set_width(inner);
                let text = format!("Volta {}, {}", p.mine.lap_number, name);
                ui.label(RichText::new(text).size(16.0).strong());
                ui.label(dim(format!("{} · {}", p.mine.car_name(), p.mine.track_name())).small());
                if corner.is_some() {
                    ui.horizontal(|ui| {
                        let w = (inner - 8.0) / 2.0;
                        for (i, name) in [(0, "Desempenho da sessão"), (1, "Dicas de condução")] {
                            let b = Button::selectable(*corner_tab == i, name);
                            if ui.add_sized([w, 26.0], b).clicked() {
                                *corner_tab = i;
                            }
                        }
                    });
                }
                ScrollArea::vertical()
                    .id_salt("curva-dicas")
                    .auto_shrink([false, false])
                    .max_height((full.y * 0.30 - 40.0).max(130.0))
                    .show(ui, |ui| match corner {
                        Some(i) if *corner_tab == 0 => {
                            let refer = c.reference.t[c.corners[i].seg.1] - c.reference.t[c.corners[i].seg.0];
                            performance(ui, &laps, &times, i, refer, p.mine.id);
                        }
                        Some(i) => {
                            if let Some(k) = c.killers.iter().find(|k| k.corner == i) {
                                tips(ui, k);
                            }
                        }
                        None => go = worst(ui, c),
                    });
            });
            card(ui, |ui| {
                let h = (ui.available_height() - 28.0 - 34.0).max(120.0);
                go = go.or(circuit_map(ui, vec2(inner, h), &c.reference, &c.corners, None, corner));
                ui.horizontal(|ui| {
                    let k = c.corners.len();
                    if k == 0 {
                        return;
                    }
                    if ui.button("‹ Anterior").clicked() {
                        go = Some(corner.map_or(k - 1, |i| (i + k - 1) % k));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Próxima ›").clicked() {
                            go = Some(corner.map_or(0, |i| (i + 1) % k));
                        }
                        ui.centered_and_justified(|ui| {
                            let loss = match corner {
                                Some(i) => c.killers.iter().find(|k| k.corner == i).map_or(0.0, |k| k.loss),
                                None => p.mine.time - p.reference.time,
                            };
                            ui.label(
                                RichText::new(format!("{name}: {loss:+.3}"))
                                    .size(15.0)
                                    .color(gap_color(loss)),
                            );
                        });
                    });
                });
            });
        });
        ui.vertical(|ui| {
            let right = full.x - left - gap - 28.0;
            card(ui, |ui| {
                ui.set_width(right);
                let h = if *show_3d { (full.y * 0.36).max(220.0) } else { 0.0 };
                super::pov::player(ui, c, pov, span, vec2(right, h), show_3d);
            });
            card(ui, |ui| {
                ui.set_width(right);
                ScrollArea::vertical()
                    .id_salt("curva-graficos")
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.set_width(right - 12.0);
                        let focus = corner.and_then(|i| {
                            let k = c.killers.iter().find(|k| k.corner == i && k.loss > 0.02)?;
                            let (a, b) = c.corners[i].phases()[k.worst_phase() as usize];
                            Some((a as f32 * ds, b as f32 * ds))
                        });
                        charts(ui, c, w, focus);
                    });
            });
        });
    });
    // O mouse sobre um gráfico leva os carros para aquele ponto.
    if !pov.playing
        && let Some(at) = w.cursor.filter(|x| (x - d).abs() > 0.01)
    {
        pov.t = c.mine.time_at(at);
        ui.ctx().request_repaint();
    }
    if let Some(i) = go {
        app.page = Page::Corner(Some(i));
    }
}

/// O tempo desta curva em cada volta da sessão.
fn performance(ui: &mut Ui, laps: &[LapMeta], times: &[(i64, Vec<f32>)], corner: usize, refer: f32, mine: i64) {
    let of = |id: i64| times.iter().find(|t| t.0 == id).and_then(|t| t.1.get(corner)).copied();
    let best = laps
        .iter()
        .filter(|m| m.clean())
        .filter_map(|m| of(m.id))
        .fold(f32::INFINITY, f32::min);
    Grid::new("curva-voltas")
        .num_columns(4)
        .striped(true)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for h in ["Volta", "Tempo na curva", "Dif. para ref.", ""] {
                ui.label(dim(h).small());
            }
            ui.end_row();
            for m in laps {
                let Some(t) = of(m.id) else { continue };
                let name = RichText::new(format!("Volta {}", m.lap_number));
                ui.label(if m.id == mine { name.color(MINE).strong() } else { name });
                ui.label(format!("{t:.3}"));
                ui.label(gap(t - refer));
                ui.label(dim(match m {
                    m if m.pit => "boxes",
                    m if !m.valid => "anulada",
                    _ if t == best => "melhor",
                    _ => "",
                }));
                ui.end_row();
            }
        });
}

fn tips(ui: &mut Ui, k: &sra_core::analysis::TimeKiller) {
    egui::Frame::new()
        .fill(PAGE)
        .corner_radius(6)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if k.loss > 0.02 {
                let cause = k.causes.first().map_or("Diferença espalhada", |c| c.as_str());
                ui.label(RichText::new(format!("Timekiller: {cause} ({:+.2} s)", k.loss)).strong());
                for c in k.causes.iter().skip(1).take(3) {
                    ui.label(format!("• {c}"));
                }
                ui.label(dim(format!("A maior parte se perde {}.", k.worst_phase().label())));
            }
            ui.label(&k.tip);
        });
    let opt = |x: Option<f32>| x.map_or("sem".to_string(), |v| format!("{v:.0} m"));
    let (a, b) = (&k.mine, &k.reference);
    let rows = [
        ("Freada", opt(a.brake_at), opt(b.brake_at)),
        (
            "Pico de freio",
            format!("{:.0}%", a.peak_brake * 100.0),
            format!("{:.0}%", b.peak_brake * 100.0),
        ),
        (
            "Ápice",
            format!("{:.0} km/h", a.min_speed),
            format!("{:.0} km/h", b.min_speed),
        ),
        ("Volta a acelerar", opt(a.throttle_at), opt(b.throttle_at)),
        (
            "Saída",
            format!("{:.0} km/h", a.exit_speed),
            format!("{:.0} km/h", b.exit_speed),
        ),
        ("Marcha", a.gear.to_string(), b.gear.to_string()),
    ];
    Grid::new("curva-numeros")
        .num_columns(3)
        .striped(true)
        .spacing([26.0, 5.0])
        .show(ui, |ui| {
            for (t, c) in [("", INK2), ("Você", MINE), ("Referência", REF)] {
                ui.label(RichText::new(t).small().color(c));
            }
            ui.end_row();
            for (name, x, y) in rows {
                ui.label(dim(name));
                ui.label(x);
                ui.label(y);
                ui.end_row();
            }
        });
}

/// As curvas que mais custam tempo na volta; devolve a clicada.
fn worst(ui: &mut Ui, c: &sra_core::analysis::Comparison) -> Option<usize> {
    let mut go = None;
    let bad: Vec<_> = c.killers.iter().filter(|k| k.loss > 0.02).collect();
    if bad.is_empty() {
        ui.label(dim("Você não perde tempo relevante em nenhuma curva."));
    }
    for k in bad {
        ui.horizontal(|ui| {
            if ui.small_button("Analisar").clicked() {
                go = Some(k.corner);
            }
            ui.label(format!("Curva {}", k.corner + 1));
            ui.label(gap(k.loss));
            if let Some(cause) = k.causes.first() {
                ui.add(Label::new(dim(cause)).truncate());
            }
        });
    }
    go
}

fn charts(ui: &mut Ui, c: &sra_core::analysis::Comparison, w: &mut Span, focus: Option<(f32, f32)>) {
    let ds = c.reference.ds;
    let (m, r) = (&c.mine, &c.reference);
    // Dentro de uma curva, a diferença começa do zero.
    let base = c.delta[r.idx(w.limits().0)];
    let delta: Vec<f32> = c.delta.iter().map(|d| d - base).collect();
    let mut one = |title, unit, height, decimals, range, a: &[f32], b: Option<&[f32]>| {
        let mut series = Vec::new();
        if let Some(data) = b {
            series.push(Series {
                name: "Referência",
                color: REF,
                data,
            });
        }
        series.push(Series {
            name: if b.is_some() { "Você" } else { "" },
            color: MINE,
            data: a,
        });
        Chart {
            title,
            unit,
            height,
            decimals,
            range,
            signed: b.is_none(),
            focus,
            series: &series,
        }
        .show(ui, ds, &c.corners, w);
    };
    one("Diferença", "s", 80.0, 3, None, &delta, None);
    one("Velocidade", "km/h", 110.0, 0, None, &m.speed, Some(&r.speed));
    let pct = |v: &[f32]| v.iter().map(|x| x * 100.0).collect::<Vec<_>>();
    let gears = |v: &[i8]| v.iter().map(|x| *x as f32).collect::<Vec<_>>();
    if r.has_pedals() {
        let range = Some((-4.0, 104.0));
        one(
            "Acelerador",
            "%",
            70.0,
            0,
            range,
            &pct(&m.throttle),
            Some(&pct(&r.throttle)),
        );
        one("Freio", "%", 70.0, 0, range, &pct(&m.brake), Some(&pct(&r.brake)));
        one("Volante", "%", 70.0, 0, None, &pct(&m.steer), Some(&pct(&r.steer)));
        one(
            "Marcha",
            "nº",
            56.0,
            0,
            Some((-0.5, 8.5)),
            &gears(&m.gear),
            Some(&gears(&r.gear)),
        );
    } else {
        ui.label(dim(
            "O jogo não publica os pedais deste rival: só velocidade e traçado são comparáveis.",
        ));
    }
    ui.label(dim("Ctrl + roda amplia, arrastar move, dois cliques voltam ao trecho inteiro").small());
}
