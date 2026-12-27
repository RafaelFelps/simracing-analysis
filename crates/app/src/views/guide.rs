use super::*;
use crate::charts::*;
use sra_core::analysis::guide_text;
use sra_core::live::LiveRef;
use sra_core::service::Live;

pub fn show(app: &mut App, ui: &mut Ui, live: &Live) {
    title(
        ui,
        "Guia de pista",
        "Montado a partir da sua volta de referência em cada carro e pista.",
    );
    let mut combos: Vec<LapMeta> = Vec::new();
    for m in app.metas.iter().filter(|m| m.kind != LapKind::Rival) {
        if !combos.iter().any(|c| c.same_track(m) && c.car == m.car) {
            combos.push(m.clone());
        }
    }
    if combos.is_empty() {
        return no_laps(app, ui);
    }
    if app.guide.is_none() {
        let now = live
            .frame
            .as_ref()
            .and_then(|f| combos.iter().find(|c| c.track == f.track && c.car == f.car));
        let first = app
            .mine_id
            .and_then(|i| app.meta(i))
            .or(now)
            .unwrap_or(&combos[0])
            .clone();
        load(app, &first);
    }
    let mut pick = None;
    ComboBox::from_id_salt("combo")
        .width(460.0)
        .selected_text(app.guide.as_ref().map_or("Escolha carro e pista".into(), |g| {
            format!("{} · {}", g.meta.track_name(), g.meta.car)
        }))
        .show_ui(ui, |ui| {
            for c in &combos {
                if ui
                    .selectable_label(false, format!("{} · {} ({})", c.track_name(), c.car, c.sim.label()))
                    .clicked()
                {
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
            "Complete uma volta válida para gerar o guia.",
        );
    };
    ui.label(dim(format!("Referência: {}", lap_label(&g.meta))));
    ui.horizontal_top(|ui| {
        let w = ui.available_width() * 0.5;
        let h = ui.available_height() - 30.0;
        card(ui, |ui| {
            let me = live
                .frame
                .as_ref()
                .filter(|f| f.track == g.meta.track && f.live)
                .map(|f| (f.lap_dist, MINE));
            track_map(
                ui,
                vec2(w - 28.0, h),
                &g.grid,
                None,
                &g.corners,
                &mut app.guide_window,
                &me.into_iter().collect::<Vec<_>>(),
            );
        });
        ScrollArea::vertical().show(ui, |ui| {
            ui.vertical(|ui| {
                for (c, s) in g.corners.iter().zip(&g.stats) {
                    card(ui, |ui| {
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
