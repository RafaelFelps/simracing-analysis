//! Uma sessão: suas voltas, o mapa com o tempo perdido em cada curva e as escolhas de
//! volta e referência, que valem também para a página da curva.

use super::sessions::{badge, tag};
use super::*;
use crate::app::{Confirm, Page, Pick};
use crate::charts::circuit_map;
use eframe::egui::text::{LayoutJob, TextWrapping};

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(id) = app.session else {
        app.page = Page::List;
        return;
    };
    let laps = app.session_laps(id);
    top_bar(app, ui, None);
    if laps.is_empty() || !app.sync_pair() {
        return empty(ui, "Esta sessão não tem mais voltas", "Volte para a lista de sessões.");
    }
    app.session_summary(id);
    let mut select = None;
    let mut corner = None;
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let gap = ui.spacing().item_spacing.x;
        let w = ui.available_width() - 6.0;
        let left = (w * 0.42).max(380.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                card(ui, |ui| {
                    ui.set_width(left - 28.0);
                    overview(app, ui, id);
                });
                card(ui, |ui| {
                    ui.set_width(left - 28.0);
                    select = laps_card(app, ui, &laps);
                });
            });
            ui.vertical(|ui| {
                let right = w - left - gap - 28.0;
                let p = app.pair.as_ref().unwrap();
                let mut losses = vec![0.0; p.cmp.corners.len()];
                for k in &p.cmp.killers {
                    losses[k.corner] = k.loss;
                }
                card(ui, |ui| {
                    ui.set_width(right);
                    corner = circuit_map(
                        ui,
                        vec2(right, 360.0),
                        &p.cmp.reference,
                        &p.cmp.corners,
                        Some(&losses),
                        None,
                    );
                });
                card(ui, |ui| {
                    ui.set_width(right);
                    corner = corner.or(segments(ui, &p.cmp, &losses));
                });
            });
        });
    });
    if let Some(id) = select {
        app.analyze(id);
    }
    if let Some(i) = corner {
        app.page = Page::Corner(Some(i));
    }
}

/// Caminho de volta, ações e os seletores de volta e referência.
pub fn top_bar(app: &mut App, ui: &mut Ui, corner: Option<&str>) {
    let mut page = None;
    ui.horizontal(|ui| {
        if ui.button("Sessões").clicked() {
            page = Some(Page::List);
        }
        ui.label(dim("›"));
        if corner.is_some() {
            if ui.button("Sessão").clicked() {
                page = Some(Page::Session);
            }
            ui.label(dim("›"));
        }
        ui.label(RichText::new(corner.unwrap_or("Sessão")).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mine = app.mine_id.and_then(|i| app.meta(i)).cloned();
            let refer = app.ref_id.and_then(|i| app.meta(i)).cloned();
            let w = ((ui.available_width() - 20.0) / 2.0).clamp(190.0, 290.0);
            if let Some(r) = &refer {
                let who = match r.kind {
                    LapKind::Own => format!("Ref.: sua volta {}", r.lap_number),
                    _ => format!("Ref.: {}", r.driver),
                };
                if lap_button(ui, w, REF, &who, r) {
                    app.pick = Some(Pick::Reference(0));
                }
            }
            if let Some(m) = &mine
                && lap_button(ui, w, MINE, &format!("Sua volta {}", m.lap_number), m)
            {
                app.pick = Some(Pick::Mine);
            }
        });
    });
    ui.add_space(2.0);
    if let Some(p) = page {
        app.page = p;
    }
    picker(app, ui);
}

fn lap_button(ui: &mut Ui, w: f32, color: Color32, name: &str, m: &LapMeta) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(w, 42.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
    p.rect_filled(
        r,
        5,
        if resp.hovered() {
            color.gamma_multiply(0.85)
        } else {
            color
        },
    );
    // Texto escuro: lê melhor que branco sobre o laranja e o azul.
    let time = p.text(
        r.right_center() - vec2(30.0, 0.0),
        Align2::RIGHT_CENTER,
        fmt_time(m.time),
        FontId::proportional(16.0),
        PAGE,
    );
    let c = r.right_center() - vec2(15.0, 0.0);
    let arrow = [vec2(-5.0, -3.0), vec2(5.0, -3.0), vec2(0.0, 4.0)].map(|v| c + v);
    p.add(Shape::convex_polygon(arrow.to_vec(), PAGE, Stroke::NONE));
    let left = p.with_clip_rect(Rect::from_min_max(r.min, pos2(time.left() - 6.0, r.bottom())));
    for (y, t, size) in [(-8.0, name.to_string(), 13.0), (10.0, conditions(m), 11.0)] {
        let at = r.left_center() + vec2(10.0, y);
        left.text(at, Align2::LEFT_CENTER, t, FontId::proportional(size), PAGE);
    }
    resp.clicked()
}

fn overview(app: &mut App, ui: &mut Ui, id: i64) {
    let (mine, refer, alone) = {
        let p = app.pair.as_ref().unwrap();
        (p.mine.clone(), p.reference.clone(), p.mine.id == p.reference.id)
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("Volta {} da sessão", mine.lap_number)).size(18.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.menu_button("Mais", |ui| {
                if ui.button("Exportar esta volta…").clicked() {
                    app.export_lap(mine.id);
                    ui.close();
                }
                if ui.button("Excluir esta volta").clicked() {
                    let t = format!("Excluir a volta de {}? Não dá para desfazer.", fmt_time(mine.time));
                    app.confirm = Some((t, Confirm::Lap(mine.id)));
                    ui.close();
                }
                if ui.button("Excluir a sessão").clicked() {
                    let n = app.session_laps(id).len();
                    let t = format!("Excluir esta sessão e suas {n} voltas? Não dá para desfazer.");
                    app.confirm = Some((t, Confirm::Session(id)));
                    ui.close();
                }
            });
        });
    });
    ui.horizontal(|ui| {
        ui.label(RichText::new(fmt_time(mine.time)).size(28.0).strong());
        ui.label(gap(mine.time - refer.time).size(16.0));
        for (on, name) in [(!mine.valid && !mine.pit, "Anulada"), (mine.pit, "Boxes")] {
            if on {
                ui.label(RichText::new(name).color(BAD_TEXT));
            }
        }
    });
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
        badge(ui.painter(), r, mine.sim);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(format!("{} · {}", mine.car_name(), mine.track_name()));
            ui.label(dim(format!("{} · {}", mine.session, date(id))).small());
        });
    });
    if alone {
        ui.label(RichText::new("Sem outra volta nesta pista para comparar. Grave ou importe mais uma.").color(WARN));
    }
    if !alone && !refer.valid {
        let t = "A referência é uma volta anulada: pode ter cortado caminho em alguma curva.";
        ui.label(RichText::new(t).color(WARN));
    }
    ui.horizontal(|ui| {
        if ui
            .button("Criar treino")
            .on_hover_text("Transforma as 3 piores curvas desta volta em etapas de coaching")
            .clicked()
        {
            app.start_flow();
        }
        if ui
            .button("Volta inteira")
            .on_hover_text("Gráficos e onboard da volta completa")
            .clicked()
        {
            app.page = Page::Corner(None);
        }
    });
    let Some(s) = app.session_summary(id) else {
        ui.label(dim("Sem voltas limpas nesta sessão para resumir."));
        return;
    };
    ui.add_space(4.0);
    let w = ui.available_width();
    line(
        ui,
        &["Estatísticas", "Tempo", "Dif. para ref."],
        [0.0, w * 0.52, w * 0.78],
        None,
        false,
    );
    let mut rows = vec![("Volta mais rápida", s.best), ("Melhor teórico", s.theoretical)];
    if s.clean > 1 {
        rows.push(("Média das limpas", s.average));
    }
    for (name, t) in rows {
        line(
            ui,
            &[name, &fmt_time(t)],
            [0.0, w * 0.52, w * 0.78],
            Some(t - refer.time),
            false,
        );
    }
    if s.clean > 1 {
        let spread = format!("±{:.2} s", s.spread);
        line(ui, &["Regularidade", &spread], [0.0, w * 0.52, w * 0.78], None, false);
    }
    for t in &s.tips {
        ui.label(dim(format!("• {t}")).small());
    }
}

/// Linha de tabela com até três colunas; a última pode ser uma diferença de tempo.
fn line(ui: &mut Ui, cells: &[&str], xs: [f32; 3], diff: Option<f32>, click: bool) -> Response {
    let sense = if click { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), sense);
    let p = ui.painter();
    if click && resp.hovered() {
        p.rect_filled(r.expand2(vec2(4.0, 2.0)), 3, RAISED);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    for (i, c) in cells.iter().enumerate() {
        let at = r.left_center() + vec2(xs[i], 0.0);
        // Uma linha só de textos com três colunas é o cabeçalho.
        let (size, color) = if cells.len() == 3 { (12.0, INK2) } else { (14.0, INK) };
        p.text(at, Align2::LEFT_CENTER, *c, FontId::proportional(size), color);
    }
    if let Some(d) = diff {
        let at = r.left_center() + vec2(xs[2], 0.0);
        p.text(
            at,
            Align2::LEFT_CENTER,
            format!("{d:+.3}"),
            FontId::proportional(14.0),
            gap_color(d),
        );
    }
    resp
}

fn laps_card(app: &App, ui: &mut Ui, laps: &[LapMeta]) -> Option<i64> {
    let p = app.pair.as_ref().unwrap();
    section(ui, "Desempenho das voltas da sessão");
    let mut pick = if laps.len() > 1 {
        lap_times(ui, laps, p.mine.id)
    } else {
        None
    };
    let w = ui.available_width();
    let xs = [0.0, w * 0.2, w * 0.42];
    line(ui, &["Volta", "Tempo", "Dif. para ref."], xs, None, false);
    let best = laps
        .iter()
        .filter(|m| m.clean())
        .map(|m| m.time)
        .fold(f32::INFINITY, f32::min);
    for m in laps {
        let name = format!("Volta {}", m.lap_number);
        let resp = line(
            ui,
            &[&name, &fmt_time(m.time)],
            xs,
            Some(m.time - p.reference.time),
            true,
        );
        let r = resp.rect;
        let paint = ui.painter();
        if m.id == p.mine.id {
            let bar = Rect::from_min_size(r.min - vec2(9.0, 0.0), vec2(3.0, r.height()));
            paint.rect_filled(bar, 1, MINE);
        }
        let at = pos2(r.left() + w * 0.62, r.center().y);
        lap_tag(paint, at, m, best);
        paint.text(
            r.right_center(),
            Align2::RIGHT_CENTER,
            format!("{:.2} L", m.fuel_used),
            FontId::proportional(12.0),
            INK2,
        );
        if resp.clicked() {
            pick = Some(m.id);
        }
    }
    pick
}

/// Selo da volta; devolve onde ele termina.
fn lap_tag(p: &Painter, at: Pos2, m: &LapMeta, best: f32) -> f32 {
    let (text, color) = match m {
        m if m.pit => ("Boxes", Color32::from_rgb(0x9a, 0x5a, 0x10)),
        m if !m.valid => ("Anulada", Color32::from_rgb(0xa8, 0x2c, 0x2d)),
        m if m.time == best => ("Mais rápida", Color32::from_rgb(0x9b, 0x2c, 0x86)),
        _ => return at.x,
    };
    tag(p, at, Align2::LEFT_CENTER, text, color).right()
}

fn segments(ui: &mut Ui, c: &sra_core::analysis::Comparison, losses: &[f32]) -> Option<usize> {
    let w = ui.available_width();
    let xs = [0.0, w * 0.3, w * 0.52];
    line(ui, &["Curva", "Tempo", "Dif. para ref."], xs, None, false);
    let mut open = None;
    for (i, k) in c.corners.iter().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(26.0);
                let t = c.mine.t[k.seg.1] - c.mine.t[k.seg.0];
                let r = Rect::from_min_size(ui.cursor().min, vec2(w, 26.0));
                let side = if k.right { "direita" } else { "esquerda" };
                let p = ui.painter();
                let cell = |x: f32, s: String, color: Color32| {
                    let at = pos2(r.left() + x, r.center().y);
                    p.text(at, Align2::LEFT_CENTER, s, FontId::proportional(14.0), color);
                };
                cell(xs[0], format!("Curva {} · {side}", i + 1), INK);
                cell(xs[1], fmt_time(t), INK);
                cell(xs[2], format!("{:+.3}", losses[i]), gap_color(losses[i]));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(Button::new("Analisar").fill(Color32::from_rgb(0x17, 0x57, 0xac)))
                        .clicked()
                    {
                        open = Some(i);
                    }
                });
            });
        });
    }
    open
}

/// Janela para trocar a volta ou a referência.
fn picker(app: &mut App, ui: &mut Ui) {
    let Some(pick) = app.pick else { return };
    let (Some(session), Some(mine)) = (app.session, app.mine_id.and_then(|i| app.meta(i)).cloned()) else {
        return;
    };
    let laps = app.session_laps(session);
    let best = laps
        .iter()
        .filter(|m| m.clean())
        .map(|m| m.time)
        .fold(f32::INFINITY, f32::min);
    let mut next = Some(pick);
    let mut chosen = None;
    let (mut import, mut default) = (false, false);
    let modal = Modal::new(Id::unique("escolher-volta")).show(ui.ctx(), |ui| {
        ui.set_width(640.0);
        ui.horizontal(|ui| {
            section(
                ui,
                if pick == Pick::Mine {
                    "Suas voltas"
                } else {
                    "Voltas de referência"
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Fechar").clicked() {
                    next = None;
                }
            });
        });
        let mut list: Vec<(String, &LapMeta)> = Vec::new();
        let current = match pick {
            Pick::Mine => {
                list.extend(laps.iter().map(|m| (format!("Volta {}", m.lap_number), m)));
                app.mine_id
            }
            Pick::Reference(tab) => {
                ui.horizontal(|ui| {
                    for (i, name) in ["Sugeridas", "Outros pilotos", "Suas voltas"].into_iter().enumerate() {
                        if ui.selectable_label(tab == i, name).clicked() {
                            next = Some(Pick::Reference(i));
                        }
                    }
                });
                list = references(app, &mine, session, tab);
                app.ref_id
            }
        };
        ui.add_space(4.0);
        ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
            if list.is_empty() {
                ui.label(dim(
                    "Nenhuma volta aqui ainda. Importe um arquivo .srlap de outro piloto.",
                ));
            }
            for (name, m) in &list {
                if lap_row(ui, name, m, current == Some(m.id), best) {
                    chosen = Some(m.id);
                }
            }
        });
        if pick != Pick::Mine {
            ui.separator();
            ui.horizontal(|ui| {
                import = ui.button("Importar volta…").clicked();
                default = ui
                    .button("Usar a atual no overlay e no guia")
                    .on_hover_text("Vira a referência padrão deste carro e pista")
                    .clicked();
            });
        }
    });
    if modal.should_close() {
        next = None;
    }
    if let Pick::Reference(_) = pick {
        if import && let Some(p) = rfd::FileDialog::new().add_filter("Volta", &["srlap"]).pick_files() {
            app.import_laps(p);
        }
        if default {
            let r = app.db.set_reference(&mine, app.ref_id);
            if app.check(r).is_some() {
                app.guide = None;
                app.info("Referência padrão atualizada");
            }
        }
        if import || default {
            next = Some(pick);
        }
    }
    if let Some(id) = chosen {
        match pick {
            Pick::Mine => app.analyze(id),
            Pick::Reference(_) => app.ref_id = Some(id),
        }
        next = None;
    }
    app.pick = next;
}

/// Candidatas à referência: sempre da mesma pista, da mais rápida para a mais lenta.
fn references<'a>(app: &'a App, mine: &LapMeta, session: i64, tab: usize) -> Vec<(String, &'a LapMeta)> {
    let mut all: Vec<&LapMeta> = app
        .metas
        .iter()
        .filter(|m| m.same_track(mine) && m.id != mine.id)
        .collect();
    all.sort_by(|a, b| a.time.total_cmp(&b.time));
    let own = |m: &LapMeta| m.kind == LapKind::Own;
    let named = |m: &LapMeta| match m.kind {
        LapKind::Own => format!("{} · volta {}", date(m.session_id), m.lap_number),
        LapKind::Rival => format!("{} (rival)", m.driver),
        LapKind::Imported => m.driver.clone(),
    };
    match tab {
        0 => {
            let first = |f: &dyn Fn(&LapMeta) -> bool| all.iter().find(|m| m.clean() && f(m)).copied();
            let mut out: Vec<(String, &LapMeta)> = Vec::new();
            for (name, m) in [
                ("Mais rápida com este carro", first(&|m| m.car == mine.car)),
                (
                    "Melhor rival da sua categoria",
                    first(&|m| !own(m) && !m.class.is_empty() && m.class == mine.class),
                ),
                ("Melhor de outro piloto", first(&|m| !own(m))),
                ("Sua melhor de sempre", first(&|m| own(m) && m.car == mine.car)),
                ("Melhor desta sessão", first(&|m| own(m) && m.session_id == session)),
                ("Mais rápida nesta pista", first(&|_| true)),
                (
                    "Outra volta desta sessão",
                    all.iter()
                        .find(|m| own(m) && !m.pit && m.session_id == session)
                        .copied(),
                ),
            ] {
                if let Some(m) = m.filter(|m| out.iter().all(|o| o.1.id != m.id)) {
                    out.push((name.into(), m));
                }
            }
            out
        }
        1 => {
            // A sua categoria primeiro; as outras servem de comparação quando você corre sozinho nela.
            all.sort_by_key(|m| m.class != mine.class);
            all.into_iter().filter(|m| !own(m)).map(|m| (named(m), m)).collect()
        }
        _ => all
            .into_iter()
            .filter(|m| own(m))
            .take(200)
            .map(|m| (named(m), m))
            .collect(),
    }
}

fn lap_row(ui: &mut Ui, name: &str, m: &LapMeta, current: bool, best: f32) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
    if current || resp.hovered() {
        p.rect_filled(r, 4, if current { AXIS } else { RAISED });
    }
    let font = FontId::proportional(14.0);
    let at = r.left_center() + vec2(8.0, 0.0);
    let t = p.text(at, Align2::LEFT_CENTER, name, font.clone(), INK);
    let t = p.text(
        t.right_center() + vec2(10.0, 0.0),
        Align2::LEFT_CENTER,
        fmt_time(m.time),
        font,
        MINE,
    );
    let left = lap_tag(&p, t.right_center() + vec2(10.0, 0.0), m, best) + 12.0;
    let info = format!("{} · {}", m.car_name(), conditions(m));
    // O que não couber depois do selo termina em reticências.
    let right = r.right() - 8.0;
    let mut job = LayoutJob::simple_singleline(info, FontId::proportional(11.0), INK2);
    job.wrap = TextWrapping::truncate_at_width((right - left).max(0.0));
    let g = p.layout_job(job);
    p.galley(pos2(right - g.size().x, r.center().y - g.size().y / 2.0), g, INK2);
    resp.clicked()
}

/// Evolução dos tempos. Voltas anuladas ou de boxes aparecem vazadas e fora da linha.
/// Devolve a volta clicada.
fn lap_times(ui: &mut Ui, laps: &[LapMeta], current: i64) -> Option<i64> {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 130.0), Sense::click());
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
        if m.id == current {
            p.circle_stroke(c, 9.0, Stroke::new(1.5, INK));
        }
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
    let q = resp.hover_pos()?;
    let i = (((q.x - plot.left()) / plot.width() * laps.len() as f32).max(0.0) as usize).min(laps.len() - 1);
    let m = &laps[i];
    let note = if m.clean() { "" } else { " (fora da média)" };
    let clicked = resp.clicked();
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text_at_pointer(format!("Volta {}: {}{note}", m.lap_number, fmt_time(m.time)));
    clicked.then_some(m.id)
}
