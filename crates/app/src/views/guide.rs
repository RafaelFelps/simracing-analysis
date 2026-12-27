//! Guia de pista: os guias prontos, para estudar antes de correr, e o que sai das suas voltas.

use super::*;
use crate::charts::*;
use sra_core::analysis::guide_text;
use sra_core::guides::{self, GuideCorner, GuideMap, TrackGuide};
use sra_core::live::LiveRef;
use sra_core::service::Live;
use std::f32::consts::TAU;

#[derive(Default)]
pub struct GuideView {
    pub open: Option<&'static str>,
    sim: Option<Sim>,
    search: String,
    /// Mostra as suas voltas em vez do guia pronto.
    pub mine: bool,
    /// Curva sob o mouse, no mapa ou na lista.
    hot: Option<usize>,
}

pub fn show(app: &mut App, ui: &mut Ui, live: &Live) {
    title(
        ui,
        "Guia de pista",
        "Estude a pista antes de correr. Depois da primeira volta limpa, o app soma os seus números.",
    );
    let now = live.frame.as_ref().map(|f| (f.track.clone(), f.layout.clone()));
    if app.guides.open.is_none() {
        // Começa pela pista em que você está ou pela última em que andou.
        let last = app.metas.first().map(|m| (m.track.clone(), m.layout.clone()));
        let found = [now.clone(), last]
            .into_iter()
            .flatten()
            .find_map(|(t, l)| guides::find(&t, &l));
        app.guides.open = Some(found.map_or("monza", |g| g.id));
    }
    ui.horizontal_top(|ui| {
        let h = ui.available_height();
        ui.vertical(|ui| {
            card(ui, |ui| {
                ui.set_width(236.0);
                ui.set_height(h - 28.0);
                list(app, ui);
            });
        });
        ui.vertical(|ui| {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(h - 28.0);
                let open = app.guides.open;
                if let Some(g) = guides::all().iter().find(|g| Some(g.id) == open) {
                    detail(app, ui, live, g);
                }
            });
        });
    });
}

fn list(app: &mut App, ui: &mut Ui) {
    let v = &mut app.guides;
    ui.horizontal(|ui| {
        for (s, name) in [
            (None, "Todos"),
            (Some(Sim::Lmu), "LMU"),
            (Some(Sim::AcEvo), "EVO"),
            (Some(Sim::Ams2), "AMS2"),
        ] {
            ui.selectable_value(&mut v.sim, s, name);
        }
    });
    ui.add(
        TextEdit::singleline(&mut v.search)
            .hint_text("Buscar pista")
            .desired_width(226.0),
    );
    ui.separator();
    let find = v.search.trim().to_lowercase();
    ScrollArea::vertical()
        .id_salt("pistas")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            // As pistas sem guia ficam no fim.
            for ready in [true, false] {
                let shown: Vec<&TrackGuide> = guides::all()
                    .iter()
                    .filter(|g| g.corners.is_empty() != ready)
                    .filter(|g| v.sim.is_none_or(|s| g.sims.contains(&s)))
                    .filter(|g| g.name.to_lowercase().contains(&find))
                    .collect();
                if !ready && !shown.is_empty() {
                    ui.add_space(8.0);
                    ui.label(dim("Ainda sem guia").small());
                }
                for g in shown {
                    let text = RichText::new(g.name).color(if ready { INK } else { INK2 });
                    let b = Button::selectable(v.open == Some(g.id), text).truncate();
                    let left = Layout::top_down_justified(Align::Min);
                    if ui.with_layout(left, |ui| ui.add(b)).inner.clicked() {
                        v.open = Some(g.id);
                        v.hot = None;
                        v.mine = false;
                    }
                }
            }
        });
}

fn detail(app: &mut App, ui: &mut Ui, live: &Live, g: &'static TrackGuide) {
    let combos = combos(app, g);
    ui.horizontal(|ui| {
        ui.label(RichText::new(g.name).size(22.0).strong());
        for s in &g.sims {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
            super::sessions::badge(ui.painter(), r, *s);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let v = &mut app.guides;
            ui.add_enabled_ui(!combos.is_empty(), |ui| {
                ui.selectable_value(&mut v.mine, true, "Minhas voltas")
                    .on_disabled_hover_text("Aparece depois da sua primeira volta limpa nesta pista");
            });
            ui.selectable_value(&mut v.mine, false, "Estudar");
        });
    });
    let mut facts = Vec::new();
    if let Some(km) = g.km {
        facts.push(format!("{km:.3} km").replace('.', ","));
    }
    if let Some(n) = g.turns {
        facts.push(format!("{n} curvas"));
        facts.push(
            if g.clockwise {
                "sentido horário"
            } else {
                "sentido anti-horário"
            }
            .into(),
        );
    }
    if !facts.is_empty() {
        ui.label(dim(facts.join(" · ")));
    }
    if app.guides.mine && !combos.is_empty() {
        return mine(app, ui, live, &combos);
    }
    let hot = app.guides.hot.take();
    let study = |ui: &mut Ui, clicked: Option<usize>| {
        if g.corners.is_empty() {
            ui.add_space(20.0);
            empty(
                ui,
                "Ainda não há guia pronto desta pista",
                "Não achei fonte confiável. Complete uma volta limpa e o app monta um com os seus dados.",
            );
            None
        } else {
            corners(ui, g, hot, clicked)
        }
    };
    app.guides.hot = if let Some(m) = &g.map {
        ui.horizontal_top(|ui| {
            let size = vec2(ui.available_width() * 0.46, ui.available_height());
            let (over, clicked) = ui.vertical(|ui| guide_map(ui, size, g, m, hot)).inner;
            ui.vertical(|ui| study(ui, clicked)).inner.or(over)
        })
        .inner
    } else {
        study(ui, None)
    };
}

/// Distância de um ponto ao segmento `a`-`b`.
fn to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_sq().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + d * t)
}

/// O traçado com as curvas numeradas. Devolve a curva sob o mouse e a clicada.
fn guide_map(
    ui: &mut Ui,
    size: Vec2,
    g: &TrackGuide,
    m: &GuideMap,
    hot: Option<usize>,
) -> (Option<usize>, Option<usize>) {
    const R: f32 = 10.0;
    let notes = if m.note.is_empty() { 40.0 } else { 84.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(size.x, size.y - notes), Sense::click());
    let max = m
        .points
        .iter()
        .fold([1.0f32; 2], |a, p| [a[0].max(p[0]), a[1].max(p[1])]);
    let area = rect.shrink(34.0);
    let k = (area.width() / max[0]).min(area.height() / max[1]);
    let origin = area.center() - vec2(max[0], max[1]) * k / 2.0;
    let at = |p: &[f32; 2]| origin + vec2(p[0], p[1]) * k;
    let line: Vec<Pos2> = m.points.iter().map(at).collect();
    let n = line.len();

    // Cada número vai para o lado mais livre da curva, longe da pista e dos outros números.
    let spots: Vec<Pos2> = m.marks.iter().flatten().map(at).collect();
    let mut labels: Vec<(usize, Pos2, Pos2)> = Vec::new();
    for (i, mark) in m.marks.iter().enumerate() {
        let Some(p) = mark.as_ref().map(at) else { continue };
        // Só o trecho de pista ao alcance dos lugares testados: isto roda a cada quadro.
        let near: Vec<(Pos2, Pos2)> = (0..n)
            .map(|j| (line[j], line[(j + 1) % n]))
            .filter(|(a, b)| to_segment(p, *a, *b) < 36.0 + R + 6.0)
            .collect();
        let free = |q: Pos2| {
            let track = near.iter().map(|(a, b)| to_segment(q, *a, *b) - R - 3.0);
            let others = labels.iter().map(|l| l.2.distance(q) - 2.0 * R - 2.0);
            let dots = spots.iter().map(|s| s.distance(q) - R - 4.0);
            track.chain(others).chain(dots).fold(f32::MAX, f32::min)
        };
        let best = (0..48)
            .map(|j| p + Vec2::angled((j % 16) as f32 * TAU / 16.0) * (18.0 + 9.0 * (j / 16) as f32))
            .map(|q| (free(q).min(3.0) - p.distance(q) * 0.05, q))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(p, |b| b.1);
        labels.push((i, p, best));
    }
    let over = resp.hover_pos().and_then(|c| {
        let near = |l: &(usize, Pos2, Pos2)| l.1.distance(c).min(l.2.distance(c));
        labels
            .iter()
            .filter(|l| near(l) < R + 4.0)
            .min_by(|a, b| near(a).total_cmp(&near(b)))
            .map(|l| l.0)
    });

    let paint = ui.painter_at(rect);
    paint.add(Shape::closed_line(line.clone(), Stroke::new(6.0, AXIS)));
    paint.add(Shape::closed_line(line.clone(), Stroke::new(2.0, INK2)));
    if m.starts_at_line && n > 1 {
        let across = (line[1] - line[0]).normalized().rot90() * 8.0;
        paint.line_segment([line[0] - across, line[0] + across], Stroke::new(3.0, INK));
    }
    for (i, p, q) in &labels {
        let c = &g.corners[*i];
        let on = over.or(hot) == Some(*i);
        let color = pace_color(c.pace);
        paint.line_segment([*p, *q], Stroke::new(1.0, INK2));
        paint.circle_filled(*p, 3.5, color);
        paint.circle(*q, R, if on { color } else { RAISED }, Stroke::new(1.5, color));
        let ink = if on { PAGE } else { INK };
        paint.text(*q, Align2::CENTER_CENTER, c.number, FontId::proportional(12.0), ink);
    }
    ui.set_width(size.x);
    if !m.note.is_empty() {
        ui.label(RichText::new(m.note).small().color(WARN));
    }
    let credit = format!("Traçado: {}. Pode diferir da variante do jogo.", m.credit);
    ui.label(dim(credit).small());
    let resp = match over {
        Some(i) => resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(g.corners[i].name),
        None => resp,
    };
    (over, over.filter(|_| resp.clicked()))
}

/// As curvas em cartões. Devolve a que está sob o mouse.
fn corners(ui: &mut Ui, g: &TrackGuide, hot: Option<usize>, clicked: Option<usize>) -> Option<usize> {
    let mut over = None;
    ScrollArea::vertical().id_salt(g.id).auto_shrink(false).show(ui, |ui| {
        ui.set_width(ui.available_width() - 8.0);
        ui.label(RichText::new(g.summary).size(15.0));
        ui.add_space(6.0);
        for (i, c) in g.corners.iter().enumerate() {
            let r = corner(ui, c, hot == Some(i));
            if r.contains_pointer() {
                over = Some(i);
            }
            if clicked == Some(i) {
                r.scroll_to_me(Some(Align::Center));
            }
        }
        ui.add_space(6.0);
        let gears = "Marchas e freadas valem para GT3 e são ponto de partida: ajuste ao seu carro.";
        ui.label(dim(gears).small());
        let note = match (g.checked, g.sources) {
            (true, s) => format!("Fontes: {s}"),
            (false, "") => "Escrito com conhecimento geral da pista: não achei guia publicado para conferir.".into(),
            (false, s) => {
                format!("Dicas escritas com conhecimento geral da pista. A fonte confirma só parte: {s}")
            }
        };
        ui.label(dim(note).small());
    });
    over
}

fn pace_color(pace: &str) -> Color32 {
    match pace {
        "lenta" => BAD_TEXT,
        "média" => WARN,
        _ => GOOD_TEXT,
    }
}

fn corner(ui: &mut Ui, c: &GuideCorner, hot: bool) -> Response {
    egui::Frame::new()
        .fill(RAISED)
        .stroke(Stroke::new(1.0, if hot { INK2 } else { RAISED }))
        .corner_radius(6)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                let p = ui.painter();
                p.circle_filled(r.center(), 14.0, AXIS);
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    c.number,
                    FontId::proportional(14.0),
                    INK,
                );
                ui.label(RichText::new(c.name).size(16.0).strong());
                let side = match c.side {
                    "D" => "direita",
                    "E" => "esquerda",
                    "D-E" => "direita e esquerda",
                    "E-D" => "esquerda e direita",
                    "D-E-D" => "direita, esquerda e direita",
                    _ => "",
                };
                if !side.is_empty() {
                    ui.label(dim(side));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(c.pace).color(pace_color(c.pace)));
                    if !c.gear.is_empty() {
                        ui.label(RichText::new(c.gear).strong());
                    }
                });
            });
            if !c.brake.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(dim("Freada:"));
                    ui.label(c.brake);
                });
            }
            if !c.tip.is_empty() {
                ui.label(c.tip);
            }
        })
        .response
}

/// Um carro por linha, entre as voltas gravadas ou importadas nesta pista.
fn combos(app: &App, g: &TrackGuide) -> Vec<LapMeta> {
    let mut out: Vec<LapMeta> = Vec::new();
    for m in app.metas.iter().filter(|m| m.kind != LapKind::Rival && m.clean()) {
        let here = guides::find(&m.track, &m.layout).is_some_and(|x| x.id == g.id);
        if here && !out.iter().any(|c| c.same_track(m) && c.car == m.car) {
            out.push(m.clone());
        }
    }
    out
}

fn mine(app: &mut App, ui: &mut Ui, live: &Live, combos: &[LapMeta]) {
    let fits = |m: &LapMeta| combos.iter().any(|c| c.same_track(m) && c.car == m.car);
    let mut pick = (!app.guide.as_ref().is_some_and(|g| fits(&g.meta))).then(|| combos[0].clone());
    let name = |c: &LapMeta| format!("{} · {} ({})", c.car, c.track_name(), c.sim.label());
    ComboBox::from_id_salt("combo")
        .width(460.0)
        .selected_text(
            app.guide
                .as_ref()
                .filter(|g| fits(&g.meta))
                .map_or(name(&combos[0]), |g| name(&g.meta)),
        )
        .show_ui(ui, |ui| {
            for c in combos {
                if ui.selectable_label(false, name(c)).clicked() {
                    pick = Some(c.clone());
                }
            }
        });
    if let Some(c) = pick {
        load(app, &c);
    }
    let Some(g) = &app.guide else {
        return empty(
            ui,
            "Sem volta limpa neste carro e pista",
            "Complete uma volta válida para gerar os seus números.",
        );
    };
    ui.label(dim(format!("Referência: {}", lap_label(&g.meta))));
    ui.horizontal_top(|ui| {
        let w = ui.available_width() * 0.5;
        let h = ui.available_height();
        let me = live
            .frame
            .as_ref()
            .filter(|f| f.track == g.meta.track && f.live)
            .map(|f| (f.lap_dist, MINE));
        ui.vertical(|ui| {
            track_map(
                ui,
                vec2(w, h),
                &g.grid,
                &g.corners,
                &mut app.guide_window,
                &me.into_iter().collect::<Vec<_>>(),
            );
        });
        ScrollArea::vertical().id_salt("minhas-curvas").show(ui, |ui| {
            ui.vertical(|ui| {
                for (c, s) in g.corners.iter().zip(&g.stats) {
                    egui::Frame::new()
                        .fill(RAISED)
                        .corner_radius(6)
                        .inner_margin(10)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width() - 8.0);
                            ui.label(RichText::new(&c.name).size(16.0).strong());
                            ui.label(guide_text(c, s));
                        });
                }
            })
        });
    });
}

fn load(app: &mut App, m: &LapMeta) {
    let r = app.db.reference_for(m);
    app.guide = app.check(r).flatten().map(|l| LiveRef::new(&l));
    if let Some(g) = &app.guide {
        app.guide_window = Span::full(g.grid.len);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Passa o mouse pelo mapa inteiro: todo número precisa responder, inclusive ao clique.
    #[test]
    fn every_number_on_the_map_can_be_picked() {
        for id in ["monza", "nordschleife", "spa"] {
            let g = guides::all().iter().find(|g| g.id == id).unwrap();
            let m = g.map.as_ref().unwrap();
            let ctx = Context::default();
            let run = |events: Vec<Event>| {
                let mut got = (None, None);
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420.0, 640.0))),
                    events,
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    got = ui.vertical(|ui| guide_map(ui, vec2(400.0, 620.0), g, m, None)).inner;
                });
                out.textures_delta.clear();
                got
            };
            run(vec![]);
            let mut seen = std::collections::BTreeSet::new();
            for i in 0..42 * 64 {
                let pos = pos2((i % 42) as f32 * 10.0, (i / 42) as f32 * 10.0);
                let Some(over) = run(vec![Event::PointerMoved(pos)]).0 else {
                    continue;
                };
                if seen.insert(over) {
                    let press = |pressed| Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    };
                    run(vec![press(true)]);
                    assert_eq!(run(vec![press(false)]).1, Some(over), "{id}");
                }
            }
            assert_eq!(seen.len(), m.marks.iter().flatten().count(), "{id}");
        }
    }
}
