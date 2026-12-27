pub mod coaching;
pub mod config;
pub mod corner;
pub mod guide;
pub mod live;
pub mod pov;
pub mod session;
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
    format!("{}  {} · {}", fmt_time(m.time), who, m.car_name())
}

/// Ar e pista, quando o jogo informa.
pub fn conditions(m: &LapMeta) -> String {
    if m.air_temp == 0.0 && m.track_temp == 0.0 {
        return String::new();
    }
    format!("Ar {:.0}° · Pista {:.0}°", m.air_temp, m.track_temp)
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
