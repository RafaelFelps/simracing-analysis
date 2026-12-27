pub mod analysis;
pub mod coaching;
pub mod config;
pub mod guide;
pub mod live;
pub mod pov;
pub mod sessions;
pub mod setups;

use crate::app::App;
use crate::theme::*;
use eframe::egui::{self, *};
use sra_core::model::*;

pub fn date(unix: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(unix, 0)
        .single()
        .map(|d| d.format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_default()
}

pub fn lap_label(m: &LapMeta) -> String {
    let who = match m.kind {
        LapKind::Own => format!("volta {}", m.lap_number),
        LapKind::Rival => format!("{} (rival)", m.driver),
        LapKind::Imported => format!("{} (importada)", m.driver),
    };
    format!("{}  {} · {}", fmt_time(m.time), who, m.car)
}

/// Seletores "sua volta" e "referência" usados em Análise e Onboard.
pub fn lap_pickers(app: &mut App, ui: &mut Ui) {
    let mine = app.mine_id.and_then(|i| app.meta(i)).cloned();
    let refer = app.ref_id.and_then(|i| app.meta(i)).cloned();
    let mut pick = (app.mine_id, app.ref_id);
    ui.horizontal(|ui| {
        swatch(ui, MINE);
        ComboBox::from_id_salt("mine")
            .width(330.0)
            .height(420.0)
            .selected_text(mine.as_ref().map_or("Escolha sua volta".into(), lap_label))
            .show_ui(ui, |ui| {
                for m in app.metas.iter().filter(|m| m.kind == LapKind::Own).take(300) {
                    let text = format!("{} · {} · {}", date(m.recorded_at), m.track_name(), lap_label(m));
                    ui.selectable_value(&mut pick.0, Some(m.id), text);
                }
            });
        ui.label("contra");
        swatch(ui, REF);
        ComboBox::from_id_salt("ref")
            .width(330.0)
            .height(420.0)
            .selected_text(refer.as_ref().map_or("Escolha a referência".into(), lap_label))
            .show_ui(ui, |ui| {
                let Some(mine) = &mine else { return };
                let mut v: Vec<_> = app
                    .metas
                    .iter()
                    .filter(|m| m.same_track(mine) && m.id != mine.id)
                    .collect();
                v.sort_by(|a, b| a.time.total_cmp(&b.time));
                for m in v {
                    ui.selectable_value(&mut pick.1, Some(m.id), lap_label(m));
                }
            });
        if ui
            .button("Importar volta…")
            .on_hover_text("Arquivo .srlap de outro piloto")
            .clicked()
            && let Some(p) = rfd::FileDialog::new().add_filter("Volta", &["srlap"]).pick_files()
        {
            app.import_laps(p);
        }
    });
    if pick.0 != app.mine_id {
        let view = app.view;
        if let Some(id) = pick.0 {
            app.analyze(id);
        }
        app.view = view;
    } else {
        app.ref_id = pick.1;
    }
}

fn swatch(ui: &mut Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
    ui.painter().rect_filled(r, 3, c);
}

pub fn no_laps(app: &mut App, ui: &mut Ui) {
    empty(
        ui,
        "Nenhuma volta gravada ainda",
        "Abra um dos jogos e complete uma volta: a gravação é automática.",
    );
    ui.vertical_centered(|ui| {
        ui.add_space(8.0);
        if ui.button("Carregar sessão de demonstração").clicked() {
            app.load_demo();
        }
    });
}
