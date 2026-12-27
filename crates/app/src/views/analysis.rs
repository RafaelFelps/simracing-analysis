use super::*;
use crate::charts::*;

pub fn show(app: &mut App, ui: &mut Ui) {
    title(ui, "Análise", "");
    if app.metas.is_empty() {
        return no_laps(app, ui);
    }
    lap_pickers(app, ui);
    if !app.sync_pair() {
        return empty(
            ui,
            "Escolha duas voltas da mesma pista",
            "Sem referência ainda? Grave mais uma volta ou importe a de outro piloto.",
        );
    }
    let mut train = false;
    let mut watch = None;
    let p = app.pair.as_mut().unwrap();
    let c = &p.cmp;
    let w = &mut p.window;
    let ds = c.reference.ds;
    let len = c.reference.len;
    ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal_top(|ui| {
            let left = (ui.available_width() * 0.42).min(520.0);
            card(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(left);
                    ui.horizontal(|ui| {
                        section(ui, &p.mine.track_name());
                        ui.label(gap(p.mine.time - p.reference.time).size(16.0));
                    });
                    legend(ui, &[("perde tempo", BAD), ("ganha tempo", GAIN)]);
                    let marks: Vec<(f32, Color32)> = w.cursor.map(|d| (d, MINE)).into_iter().collect();
                    track_map(
                        ui,
                        vec2(left, 290.0),
                        &c.reference,
                        Some(&c.delta),
                        &c.corners,
                        w,
                        &marks,
                    );
                });
            });
            card(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        section(ui, "Timekillers");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .button("Criar treino")
                                .on_hover_text("Transforma as 3 piores curvas em etapas de coaching")
                                .clicked()
                            {
                                train = true;
                            }
                        });
                    });
                    let bad: Vec<_> = c.killers.iter().filter(|k| k.loss > 0.02).collect();
                    let total: f32 = bad.iter().map(|k| k.loss).sum();
                    ui.label(dim(if bad.is_empty() {
                        "Você não perde tempo relevante em nenhuma curva.".to_string()
                    } else {
                        format!(
                            "{total:.2} s perdidos em {} curvas. Amplie uma para ver os detalhes nos gráficos.",
                            bad.len()
                        )
                    }));
                    ScrollArea::vertical().id_salt("tk").max_height(270.0).show(ui, |ui| {
                        for k in bad {
                            let corner = &c.corners[k.corner];
                            egui::Frame::new()
                                .fill(RAISED)
                                .corner_radius(6)
                                .inner_margin(10)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&corner.name).size(16.0).strong());
                                        ui.label(gap(k.loss).size(16.0));
                                        ui.label(dim(format!("mais {}", k.worst_phase().label())));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if ui.small_button("Onboard").clicked() {
                                                watch = Some(c.mine.t[corner.seg.0]);
                                            }
                                            if ui.small_button("Ampliar").clicked() {
                                                (w.from, w.to) = (corner.seg.0 as f32 * ds, corner.seg.1 as f32 * ds);
                                            }
                                        });
                                    });
                                    for s in k.causes.iter().take(3) {
                                        ui.label(format!("• {s}"));
                                    }
                                    ui.label(dim(&k.tip));
                                });
                        }
                    });
                });
            });
        });
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                legend(ui, &[("Você", MINE), ("Referência", REF)]);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Volta inteira").clicked() {
                        (w.from, w.to) = (0.0, len);
                    }
                    ui.label(dim("Ctrl + roda amplia, arrastar move").small());
                });
            });
            let gears = |g: &sra_core::analysis::Grid| g.gear.iter().map(|x| *x as f32).collect::<Vec<_>>();
            let pct = |v: &[f32]| v.iter().map(|x| x * 100.0).collect::<Vec<_>>();
            let (m, r) = (&c.mine, &c.reference);
            let one = |title, unit, height, decimals, range, a: &[f32], b: &[f32], ui: &mut Ui, w: &mut Span| {
                Chart {
                    title,
                    unit,
                    height,
                    decimals,
                    range,
                    signed: false,
                    series: &[
                        Series {
                            name: "Referência",
                            color: REF,
                            data: b,
                        },
                        Series {
                            name: "Você",
                            color: MINE,
                            data: a,
                        },
                    ],
                }
                .show(ui, ds, len, &c.corners, w);
            };
            Chart {
                title: "Diferença acumulada: acima de zero você está atrás",
                unit: "s",
                height: 100.0,
                decimals: 3,
                range: None,
                signed: true,
                series: &[Series {
                    name: "",
                    color: INK,
                    data: &c.delta,
                }],
            }
            .show(ui, ds, len, &c.corners, w);
            one("Velocidade", "km/h", 170.0, 0, None, &m.speed, &r.speed, ui, w);
            if r.has_pedals() {
                one(
                    "Acelerador",
                    "%",
                    80.0,
                    0,
                    Some((-4.0, 104.0)),
                    &pct(&m.throttle),
                    &pct(&r.throttle),
                    ui,
                    w,
                );
                one(
                    "Freio",
                    "%",
                    80.0,
                    0,
                    Some((-4.0, 104.0)),
                    &pct(&m.brake),
                    &pct(&r.brake),
                    ui,
                    w,
                );
                one("Volante", "%", 80.0, 0, None, &pct(&m.steer), &pct(&r.steer), ui, w);
                one("Marcha", "nº", 60.0, 0, Some((-0.5, 8.5)), &gears(m), &gears(r), ui, w);
            } else {
                ui.label(dim(
                    "O jogo não publica os pedais deste rival: só velocidade e traçado são comparáveis.",
                ));
            }
        });
        ui.add_space(4.0);
        card(ui, |ui| {
            section(ui, "Curva a curva");
            ui.label(dim("Você / referência").small());
            Grid::new("curvas")
                .num_columns(8)
                .striped(true)
                .spacing([22.0, 6.0])
                .show(ui, |ui| {
                    for h in [
                        "Curva",
                        "Diferença",
                        "Freada (m)",
                        "Pico freio (%)",
                        "Ápice (km/h)",
                        "Acelera em (m)",
                        "Saída (km/h)",
                        "Marcha",
                    ] {
                        ui.label(dim(h).small());
                    }
                    ui.end_row();
                    let mut order: Vec<_> = c.killers.iter().collect();
                    order.sort_by_key(|k| k.corner);
                    let opt = |x: Option<f32>| x.map_or("sem".to_string(), |v| format!("{v:.0}"));
                    for k in order {
                        let (a, b) = (&k.mine, &k.reference);
                        ui.label(&c.corners[k.corner].name);
                        ui.label(gap(k.loss));
                        ui.label(format!("{} / {}", opt(a.brake_at), opt(b.brake_at)));
                        ui.label(format!("{:.0} / {:.0}", a.peak_brake * 100.0, b.peak_brake * 100.0));
                        ui.label(format!("{:.0} / {:.0}", a.min_speed, b.min_speed));
                        ui.label(format!("{} / {}", opt(a.throttle_at), opt(b.throttle_at)));
                        ui.label(format!("{:.0} / {:.0}", a.exit_speed, b.exit_speed));
                        ui.label(format!("{} / {}", a.gear, b.gear));
                        ui.end_row();
                    }
                });
        });
    });
    if train {
        app.start_flow();
    }
    if let Some(t) = watch {
        app.pov.t = t;
        app.pov.playing = true;
        app.view = crate::app::View::Pov;
    }
}
