use super::*;
use crate::app::Confirm;

pub fn show(app: &mut App, ui: &mut Ui) {
    title(ui, "Sessões", "");
    if app.metas.is_empty() {
        return no_laps(app, ui);
    }
    // Voltas importadas ficam fora: elas não são uma sessão sua.
    let mut ids: Vec<i64> = Vec::new();
    for m in app
        .metas
        .iter()
        .filter(|m| m.kind == LapKind::Own && app.sim_filter.is_none_or(|s| s == m.sim))
    {
        if !ids.contains(&m.session_id) {
            ids.push(m.session_id);
        }
    }
    if app.session.is_none_or(|s| !ids.contains(&s)) {
        app.session = ids.first().copied();
    }
    Panel::left("sessoes")
        .default_size(290.0)
        .frame(egui::Frame::new().inner_margin(Margin {
            right: 12,
            ..Margin::ZERO
        }))
        .show(ui, |ui| {
            ComboBox::from_id_salt("jogo")
                .width(260.0)
                .selected_text(app.sim_filter.map_or("Todos os jogos", |s| s.label()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.sim_filter, None, "Todos os jogos");
                    for s in Sim::GAMES {
                        ui.selectable_value(&mut app.sim_filter, Some(s), s.label());
                    }
                });
            ScrollArea::vertical().show(ui, |ui| {
                for id in &ids {
                    let laps: Vec<_> = app
                        .metas
                        .iter()
                        .filter(|m| m.session_id == *id && m.kind == LapKind::Own)
                        .collect();
                    let m = laps[0];
                    let best = laps
                        .iter()
                        .filter(|m| m.clean())
                        .map(|m| m.time)
                        .fold(f32::INFINITY, f32::min);
                    let text = format!(
                        "{}\n{} · {}\n{} · {} voltas · {}",
                        m.track_name(),
                        m.sim.label(),
                        m.car,
                        date(*id),
                        laps.len(),
                        fmt_time(best)
                    );
                    let b = Button::selectable(app.session == Some(*id), RichText::new(text).size(13.0)).wrap();
                    if ui.add_sized([265.0, 62.0], b).clicked() {
                        app.session = Some(*id);
                    }
                }
            });
        });
    let Some(id) = app.session else {
        return empty(ui, "Nenhuma sessão deste jogo", "Troque o filtro ao lado.");
    };
    CentralPanel::default()
        .frame(egui::Frame::new().inner_margin(Margin {
            left: 14,
            ..Margin::ZERO
        }))
        .show(ui, |ui| {
            ScrollArea::vertical().show(ui, |ui| detail(app, ui, id));
        });
}

fn detail(app: &mut App, ui: &mut Ui, id: i64) {
    let laps: Vec<LapMeta> = app
        .metas
        .iter()
        .filter(|m| m.session_id == id && m.kind != LapKind::Imported)
        .cloned()
        .collect();
    let Some(first) = laps.iter().find(|m| m.kind == LapKind::Own).cloned() else {
        return;
    };
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            section(ui, &first.track_name());
            ui.label(dim(format!(
                "{} · {} · {} · {}",
                first.car,
                first.session,
                date(id),
                first.driver
            )));
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            if ui.button("Excluir sessão").clicked() {
                app.confirm = Some((
                    format!(
                        "Excluir esta sessão e suas {} voltas? Não dá para desfazer.",
                        laps.len()
                    ),
                    Confirm::Session(id),
                ));
            }
        });
    });
    if let Some(s) = app.session_summary(id) {
        ui.horizontal_wrapped(|ui| {
            tile(
                ui,
                "Melhor volta",
                &fmt_time(s.best),
                &format!(
                    "{} no ritmo",
                    if s.clean == 1 {
                        "1 volta".into()
                    } else {
                        format!("{} voltas", s.clean)
                    }
                ),
            );
            tile(
                ui,
                "Volta teórica",
                &fmt_time(s.theoretical),
                &format!("{:.2} s abaixo da melhor", s.best - s.theoretical),
            );
            tile(ui, "Média", &fmt_time(s.average), "sem voltas lentas");
            tile(
                ui,
                "Regularidade",
                &if s.clean > 1 {
                    format!("±{:.2} s", s.spread)
                } else {
                    "--".into()
                },
                if s.clean > 1 {
                    "desvio entre voltas"
                } else {
                    "precisa de 2 voltas limpas"
                },
            );
        });
        if !s.tips.is_empty() {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                section(ui, "Resumo da sessão");
                for t in &s.tips {
                    ui.label(format!("• {t}"));
                }
            });
        }
    } else {
        ui.label(dim("Sem voltas válidas nesta sessão para resumir."));
    }
    let own: Vec<&LapMeta> = laps.iter().filter(|m| m.kind == LapKind::Own).collect();
    if own.len() > 1 {
        card(ui, |ui| lap_times(ui, &own));
    }
    let best = own
        .iter()
        .filter(|m| m.clean())
        .map(|m| m.time)
        .fold(f32::INFINITY, f32::min);
    card(ui, |ui| {
        Grid::new("voltas")
            .num_columns(9)
            .striped(true)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for h in [
                    "Volta",
                    "Tempo",
                    "Diferença",
                    "Terço 1",
                    "Terço 2",
                    "Terço 3",
                    "Comb.",
                    "Situação",
                    "",
                ] {
                    ui.label(dim(h).small());
                }
                ui.end_row();
                for m in &laps {
                    ui.label(if m.kind == LapKind::Rival {
                        m.driver.clone()
                    } else {
                        m.lap_number.to_string()
                    });
                    ui.label(RichText::new(fmt_time(m.time)).strong());
                    if best.is_finite() {
                        ui.label(gap(m.time - best));
                    } else {
                        ui.label("");
                    }
                    for t in m.thirds {
                        ui.label(format!("{t:.3}"));
                    }
                    ui.label(if m.kind == LapKind::Own {
                        format!("{:.2} L", m.fuel_used)
                    } else {
                        "".into()
                    });
                    ui.label(dim(match m {
                        m if m.kind == LapKind::Rival => "rival",
                        m if m.pit => "boxes",
                        m if !m.valid => "anulada",
                        m if m.time == best => "melhor",
                        _ => "válida",
                    }));
                    ui.horizontal(|ui| {
                        if m.kind == LapKind::Own && ui.small_button("Analisar").clicked() {
                            app.analyze(m.id);
                        }
                        if ui
                            .small_button("Referência")
                            .on_hover_text("Para comparar, guiar e alimentar o overlay neste carro e pista")
                            .clicked()
                        {
                            // A referência vale para o carro da sessão, mesmo que a volta seja de um rival.
                            let r = app.db.set_reference(&first, Some(m.id));
                            if app.check(r).is_some() {
                                app.ref_id = Some(m.id);
                                app.guide = None;
                                app.info("Referência atualizada");
                            }
                        }
                        if ui.small_button("Exportar").clicked() {
                            app.export_lap(m.id);
                        }
                        if ui.small_button("Excluir").clicked() {
                            app.confirm = Some((
                                format!("Excluir a volta de {}? Não dá para desfazer.", fmt_time(m.time)),
                                Confirm::Lap(m.id),
                            ));
                        }
                    });
                    ui.end_row();
                }
            });
    });
}

/// Evolução dos tempos. Voltas anuladas ou de boxes aparecem vazadas e fora da linha.
fn lap_times(ui: &mut Ui, laps: &[&LapMeta]) {
    section(ui, "Tempo por volta");
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 130.0), Sense::hover());
    let plot = Rect::from_min_max(r.min + vec2(64.0, 8.0), r.max - vec2(12.0, 20.0));
    let lo = laps.iter().map(|m| m.time).fold(f32::INFINITY, f32::min);
    // Limita o eixo para uma volta muito lenta não achatar o resto.
    let hi = laps
        .iter()
        .map(|m| m.time)
        .fold(0.0, f32::max)
        .min(lo * 1.08)
        .max(lo + 0.5);
    let pad = (hi - lo) * 0.1;
    let (lo, hi) = (lo - pad, hi + pad);
    let p = ui.painter();
    let y = |t: f32| plot.bottom() - (t.min(hi) - lo) / (hi - lo) * plot.height();
    let x = |i: usize| plot.left() + (i as f32 + 0.5) / laps.len() as f32 * plot.width();
    for k in 0..4 {
        let t = lo + (hi - lo) * k as f32 / 3.0;
        p.line_segment(
            [pos2(plot.left(), y(t)), pos2(plot.right(), y(t))],
            Stroke::new(1.0, GRID),
        );
        p.text(
            pos2(plot.left() - 6.0, y(t)),
            Align2::RIGHT_CENTER,
            fmt_time(t),
            FontId::proportional(11.0),
            INK2,
        );
    }
    let clean: Vec<Pos2> = laps
        .iter()
        .enumerate()
        .filter(|(_, m)| m.clean())
        .map(|(i, m)| pos2(x(i), y(m.time)))
        .collect();
    p.add(Shape::line(clean, Stroke::new(2.0, MINE)));
    let every = laps.len().div_ceil(20);
    for (i, m) in laps.iter().enumerate() {
        let c = pos2(x(i), y(m.time));
        if m.clean() {
            p.circle(c, 5.0, MINE, Stroke::new(2.0, SURFACE));
        } else {
            p.circle(c, 5.0, SURFACE, Stroke::new(2.0, INK2));
        }
        if i % every == 0 {
            p.text(
                pos2(c.x, r.bottom() - 6.0),
                Align2::CENTER_CENTER,
                m.lap_number,
                FontId::proportional(11.0),
                INK2,
            );
        }
    }
    if let Some(q) = resp.hover_pos() {
        let i = (((q.x - plot.left()) / plot.width() * laps.len() as f32).max(0.0) as usize).min(laps.len() - 1);
        let m = laps[i];
        resp.on_hover_text_at_pointer(format!(
            "Volta {}: {}{}",
            m.lap_number,
            fmt_time(m.time),
            if m.clean() { "" } else { " (fora da média)" }
        ));
    }
}
