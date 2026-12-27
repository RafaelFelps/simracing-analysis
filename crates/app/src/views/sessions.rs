//! Lista de sessões: filtros à esquerda, tabela ou cartões à direita.

use super::*;

const PER_PAGE: usize = 20;

#[derive(Default)]
pub struct ListView {
    game: Option<Sim>,
    track: Option<String>,
    class: Option<String>,
    car: Option<String>,
    kind: Option<String>,
    fastest_only: bool,
    /// Só sessões dos últimos dias.
    days: Option<i64>,
    cards: bool,
    closed: bool,
    page: usize,
}

struct Row {
    id: i64,
    /// Uma volta qualquer da sessão: jogo, pista, carro e tipo são iguais em todas.
    m: LapMeta,
    best: f32,
    laps: usize,
    clean: usize,
}

/// Uma linha por sessão do piloto. Voltas de rivais e importadas não formam sessão.
fn rows(app: &App) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for m in app.metas.iter().filter(|m| m.kind == LapKind::Own) {
        if out.last().is_none_or(|r| r.id != m.session_id) {
            out.push(Row {
                id: m.session_id,
                m: m.clone(),
                best: f32::INFINITY,
                laps: 0,
                clean: 0,
            });
        }
        let r = out.last_mut().unwrap();
        r.laps += 1;
        if m.clean() {
            r.clean += 1;
            r.best = r.best.min(m.time);
        }
    }
    out
}

impl ListView {
    fn keep(&self, r: &Row, now: i64) -> bool {
        let is = |f: &Option<String>, v: &str| f.as_deref().is_none_or(|f| f == v);
        self.game.is_none_or(|g| g == r.m.sim)
            && is(&self.track, &r.m.track_name())
            && is(&self.class, &r.m.class)
            && is(&self.car, &r.m.car)
            && is(&self.kind, &r.m.session)
            && self.days.is_none_or(|d| r.id >= now - d * 86_400)
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if app.metas.iter().all(|m| m.kind != LapKind::Own) {
        title(ui, "Suas sessões", "");
        return no_laps(app, ui);
    }
    let all = rows(app);
    let now = chrono::Utc::now().timestamp();
    let l = &mut app.list;
    let mut list: Vec<&Row> = all.iter().filter(|r| l.keep(r, now)).collect();
    if l.fastest_only {
        let same = |a: &Row, b: &Row| a.m.same_track(&b.m) && a.m.car == b.m.car;
        let beaten = |r: &Row| list.iter().any(|o| same(o, r) && (o.best, o.id) < (r.best, r.id));
        list = list
            .iter()
            .filter(|r| r.best.is_finite() && !beaten(r))
            .copied()
            .collect();
    }
    let pages = list.len().div_ceil(PER_PAGE).max(1);
    l.page = l.page.min(pages - 1);

    ui.horizontal(|ui| {
        title(ui, "Suas sessões", "");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            pager(ui, &mut l.page, pages);
            ui.selectable_value(&mut l.cards, true, "Cartões");
            ui.selectable_value(&mut l.cards, false, "Lista");
        });
    });
    let mut open = None;
    let shown = &list[l.page * PER_PAGE..((l.page + 1) * PER_PAGE).min(list.len())];
    ui.horizontal_top(|ui| {
        let h = ui.available_height();
        ui.vertical(|ui| filters(ui, l, &all, h));
        ui.vertical(|ui| {
            card(ui, |ui| {
                let width = ui.available_width();
                ui.set_width(width);
                ui.set_height(h - 28.0);
                ScrollArea::vertical()
                    .auto_shrink(false)
                    .max_height(h - 28.0 - 30.0)
                    .show(ui, |ui| {
                        if shown.is_empty() {
                            empty(
                                ui,
                                "Nenhuma sessão com estes filtros",
                                "Mude ou limpe os filtros ao lado.",
                            );
                        } else if l.cards {
                            open = cards(ui, shown);
                        } else {
                            open = table(ui, shown);
                        }
                    });
                let n = list.len();
                ui.label(
                    dim(if n == 1 {
                        "1 sessão".into()
                    } else {
                        format!("{n} sessões")
                    })
                    .small(),
                );
            });
        });
    });
    if let Some(id) = open {
        app.open_session(id);
    }
}

fn pager(ui: &mut Ui, page: &mut usize, pages: usize) {
    if pages < 2 {
        return;
    }
    if ui.add_enabled(*page + 1 < pages, Button::new("›")).clicked() {
        *page += 1;
    }
    // Janela de até 5 páginas em volta da atual.
    let from = page.saturating_sub(2).min(pages.saturating_sub(5));
    for i in (from..(from + 5).min(pages)).rev() {
        ui.selectable_value(page, i, (i + 1).to_string());
    }
    if ui.add_enabled(*page > 0, Button::new("‹")).clicked() {
        *page -= 1;
    }
}

fn filters(ui: &mut Ui, l: &mut ListView, all: &[Row], h: f32) {
    if l.closed {
        if ui.button("Filtros ›").clicked() {
            l.closed = false;
        }
        return;
    }
    card(ui, |ui| {
        ui.set_width(200.0);
        ui.set_height(h - 28.0);
        ui.horizontal(|ui| {
            section(ui, "Filtros");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("‹").on_hover_text("Esconder os filtros").clicked() {
                    l.closed = true;
                }
            });
        });
        ui.separator();
        let before = (l.game, l.track.clone(), l.class.clone(), l.car.clone());
        let options = |pick: &dyn Fn(&Row) -> String| {
            let mut v: Vec<String> = all
                .iter()
                .filter(|r| before.0.is_none_or(|g| g == r.m.sim))
                .map(pick)
                .filter(|s| !s.is_empty())
                .collect();
            v.sort();
            v.dedup();
            v
        };
        ui.label("Jogo");
        ComboBox::from_id_salt("f-jogo")
            .width(200.0)
            .selected_text(l.game.map_or("Todos", |s| s.label()))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut l.game, None, "Todos");
                for s in Sim::GAMES.into_iter().chain([Sim::Demo]) {
                    if all.iter().any(|r| r.m.sim == s) {
                        ui.selectable_value(&mut l.game, Some(s), s.label());
                    }
                }
            });
        if l.game != before.0 {
            (l.track, l.class, l.car, l.kind) = (None, None, None, None);
        }
        choice(ui, "Circuito", &mut l.track, options(&|r| r.m.track_name()));
        choice(ui, "Categoria", &mut l.class, options(&|r| r.m.class.clone()));
        choice(ui, "Carro", &mut l.car, options(&|r| r.m.car.clone()));
        choice(ui, "Tipo de sessão", &mut l.kind, options(&|r| r.m.session.clone()));
        ui.label("Período");
        ui.horizontal_wrapped(|ui| {
            for (d, name) in [
                (Some(1), "24 h"),
                (Some(7), "7 dias"),
                (Some(30), "30 dias"),
                (None, "Sempre"),
            ] {
                ui.selectable_value(&mut l.days, d, name);
            }
        });
        ui.checkbox(&mut l.fastest_only, "Só a mais rápida por pista e carro");
        ui.add_space(6.0);
        if ui.button("Limpar filtros").clicked() {
            *l = ListView {
                cards: l.cards,
                ..Default::default()
            };
        }
    });
}

fn choice(ui: &mut Ui, name: &str, value: &mut Option<String>, options: Vec<String>) {
    // Jogos que não informam a categoria deixariam uma caixa sem nada para escolher.
    if options.is_empty() {
        return;
    }
    ui.label(name);
    ComboBox::from_id_salt(name)
        .width(200.0)
        .truncate()
        .selected_text(value.clone().unwrap_or("Todos".into()))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, "Todos");
            for o in options {
                ui.selectable_value(value, Some(o.clone()), o);
            }
        });
}

/// Etiqueta colorida do jogo.
pub fn badge(p: &Painter, r: Rect, sim: Sim) {
    let (text, color) = match sim {
        Sim::Lmu => ("LMU", Color32::from_rgb(0xc2, 0x1f, 0x3a)),
        Sim::Ac => ("AC", Color32::from_rgb(0x9a, 0x2a, 0x1f)),
        Sim::AcEvo => ("EVO", Color32::from_rgb(0x1f, 0x5f, 0xb0)),
        Sim::Ams2 => ("AMS2", Color32::from_rgb(0x1c, 0x7a, 0x4a)),
        Sim::Demo => ("DEMO", AXIS),
    };
    p.rect_filled(r, r.width() * 0.14, color);
    let size = r.width() * 0.33;
    p.text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(size), INK);
}

/// Texto pequeno dentro de um fundo arredondado; devolve a área ocupada.
pub fn tag(p: &Painter, at: Pos2, align: Align2, text: &str, fill: Color32) -> Rect {
    let g = p.layout_no_wrap(text.into(), FontId::proportional(11.0), INK);
    let r = align.anchor_size(at, g.size() + vec2(12.0, 6.0));
    p.rect_filled(r, 4, fill);
    p.galley(r.min + vec2(6.0, 3.0), g, INK);
    r
}

fn laps_text(r: &Row) -> (String, Color32) {
    let n = if r.laps == 1 {
        "1 volta".into()
    } else {
        format!("{} voltas", r.laps)
    };
    (n, if r.clean > 0 { GOOD_TEXT } else { INK2 })
}

fn table(ui: &mut Ui, rows: &[&Row]) -> Option<i64> {
    let w = ui.available_width();
    // Colunas fixas à direita; o circuito fica com o resto.
    let wide = w > 760.0;
    let right = |x: f32| w - x;
    let (kind, best, laps, cond, when) = if wide {
        (right(570.0), right(445.0), right(345.0), right(255.0), right(130.0))
    } else {
        (right(410.0), right(300.0), right(210.0), w + 50.0, right(130.0))
    };
    let (head, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
    let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(head));
    p.rect_filled(head, 4, RAISED);
    for (x, name) in [
        (12.0, "Jogo"),
        (66.0, "Circuito"),
        (kind, "Tipo"),
        (best, "Melhor volta"),
        (laps, "Voltas"),
        (cond, "Condições"),
        (when, "Data"),
    ] {
        let at = head.left_center() + vec2(x, 0.0);
        p.text(at, Align2::LEFT_CENTER, name, FontId::proportional(13.0), INK);
    }
    let mut open = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    for (i, s) in rows.iter().enumerate() {
        let (r, resp) = ui.allocate_exact_size(vec2(w, 46.0), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
        let fill = match (resp.hovered(), i % 2) {
            (true, _) => AXIS,
            (_, 0) => SURFACE,
            _ => Color32::from_rgb(0x20, 0x20, 0x20),
        };
        p.rect_filled(r, 4, fill);
        let at = |x: f32, y: f32| pos2(r.left() + x, r.center().y + y);
        let text = |x: f32, y: f32, t: String, size: f32, c: Color32| {
            p.text(at(x, y), Align2::LEFT_CENTER, t, FontId::proportional(size), c);
        };
        badge(&p, Rect::from_center_size(at(28.0, 0.0), Vec2::splat(32.0)), s.m.sim);
        // Nomes longos param antes da coluna seguinte.
        let name = p.with_clip_rect(Rect::from_x_y_ranges(r.left()..=r.left() + kind - 8.0, r.y_range()));
        for (y, t, size, c) in [(-8.0, s.m.track_name(), 15.0, INK), (10.0, s.m.car_name(), 12.0, INK2)] {
            name.text(at(66.0, y), Align2::LEFT_CENTER, t, FontId::proportional(size), c);
        }
        tag(&p, at(kind, 0.0), Align2::LEFT_CENTER, &s.m.session, AXIS);
        text(best, 0.0, fmt_time(s.best), 15.0, INK);
        let (n, c) = laps_text(s);
        text(laps, 0.0, n, 13.0, c);
        text(cond, 0.0, conditions(&s.m), 12.0, INK2);
        text(when, 0.0, date(s.id), 12.0, INK);
        if resp.clicked() {
            open = Some(s.id);
        }
    }
    open
}

fn cards(ui: &mut Ui, rows: &[&Row]) -> Option<i64> {
    let gap = 8.0;
    let per = ((ui.available_width() / 310.0) as usize).max(1);
    let w = (ui.available_width() - gap * (per - 1) as f32) / per as f32;
    let mut open = None;
    for line in rows.chunks(per) {
        ui.horizontal(|ui| {
            for s in line {
                let (r, resp) = ui.allocate_exact_size(vec2(w, 92.0), Sense::click());
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(r));
                p.rect_filled(r, 6, if resp.hovered() { AXIS } else { RAISED });
                badge(
                    &p,
                    Rect::from_min_size(r.min + vec2(10.0, 16.0), Vec2::splat(60.0)),
                    s.m.sim,
                );
                let x = r.left() + 82.0;
                let tag = tag(
                    &p,
                    r.right_top() + vec2(-8.0, 8.0),
                    Align2::RIGHT_TOP,
                    &s.m.session,
                    SURFACE,
                );
                let name = p.with_clip_rect(Rect::from_x_y_ranges(x..=tag.left() - 6.0, r.y_range()));
                let row = |p: &Painter, y: f32, t: String, size: f32, c: Color32| {
                    p.text(
                        pos2(x, r.top() + y),
                        Align2::LEFT_CENTER,
                        t,
                        FontId::proportional(size),
                        c,
                    );
                };
                row(&name, 19.0, s.m.track_name(), 15.0, INK);
                row(&p, 38.0, s.m.car_name(), 13.0, INK2);
                row(&p, 57.0, fmt_time(s.best), 14.0, INK);
                let (n, c) = laps_text(s);
                row(&p, 76.0, n, 12.0, c);
                let at = r.right_bottom() + vec2(-10.0, -16.0);
                p.text(at, Align2::RIGHT_CENTER, date(s.id), FontId::proportional(12.0), INK2);
                if resp.clicked() {
                    open = Some(s.id);
                }
            }
        });
    }
    open
}
