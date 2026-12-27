//! Guia de pista: os guias prontos, para estudar antes de correr, e o que sai das suas voltas.

use super::*;
use crate::charts::*;
use sra_core::analysis::guide_text;
use sra_core::guides::{self, GuideCorner, TrackGuide};
use sra_core::live::LiveRef;
use sra_core::service::Live;

#[derive(Default)]
pub struct GuideView {
    pub open: Option<&'static str>,
    sim: Option<Sim>,
    search: String,
    /// Mostra as suas voltas em vez do guia pronto.
    pub mine: bool,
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
    if g.corners.is_empty() {
        ui.add_space(20.0);
        return empty(
            ui,
            "Ainda não há guia pronto desta pista",
            "Não achei fonte confiável. Complete uma volta limpa e o app monta um com os seus dados.",
        );
    }
    ScrollArea::vertical().id_salt(g.id).auto_shrink(false).show(ui, |ui| {
        ui.set_width(ui.available_width() - 8.0);
        ui.label(RichText::new(g.summary).size(15.0));
        ui.add_space(6.0);
        for c in &g.corners {
            corner(ui, c);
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
}

fn corner(ui: &mut Ui, c: &GuideCorner) {
    egui::Frame::new()
        .fill(RAISED)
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
                    let color = match c.pace {
                        "lenta" => BAD_TEXT,
                        "média" => WARN,
                        _ => GOOD_TEXT,
                    };
                    ui.label(RichText::new(c.pace).color(color));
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
        });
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
