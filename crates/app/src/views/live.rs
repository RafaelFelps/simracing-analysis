use crate::app::App;
use crate::charts::{legend, meter};
use crate::theme::*;
use eframe::egui::*;
use sra_core::model::*;
use sra_core::service::Live;
use std::sync::atomic::Ordering::Relaxed;

pub fn show(app: &mut App, ui: &mut Ui, live: &Live) {
    let (Some(f), Some(sim)) = (&live.frame, live.sim) else {
        empty(
            ui,
            "Aguardando um jogo",
            "Le Mans Ultimate, Assetto Corsa, Assetto Corsa EVO e Automobilista 2 são detectados sozinhos.",
        );
        ui.vertical_centered(|ui| {
            ui.label(
                dim(
                    "No Automobilista 2, ligue antes a memória compartilhada \"Project CARS 2\" nas opções de sistema.",
                )
                .small(),
            );
            ui.add_space(8.0);
            if ui.button("Ver demonstração ao vivo").clicked() {
                app.set_demo(true);
            }
        });
        return;
    };
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            title(
                ui,
                &track_label(&f.track, &f.layout),
                &format!("{} · {} · {}", sim.label(), car_label(&f.car, &f.class), f.session),
            )
        });
        if app.shared.demo.load(Relaxed) {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if ui.button("Encerrar demonstração").clicked() {
                    app.set_demo(false);
                }
            });
        }
    });
    if f.track_length < 100.0 {
        ui.label(RichText::new("Este modo não tem voltas (como o Free Roam do AC EVO), então nada é gravado. Use treino, classificação ou corrida em um circuito.").color(WARN));
    } else if !f.live {
        ui.label(RichText::new("Fora da pista ou em pausa: a gravação continua quando você voltar.").color(WARN));
    }
    ui.horizontal_wrapped(|ui| {
        tile(
            ui,
            "Volta atual",
            &fmt_time(f.lap_time),
            &format!("volta {}{}", f.lap_number, if f.lap_valid { "" } else { " · anulada" }),
        );
        tile(ui, "Última", &fmt_time(f.last_lap), "");
        tile(
            ui,
            "Velocidade",
            &format!("{:.0} km/h", f.speed * 3.6),
            &format!("marcha {}", gear(f.gear)),
        );
        tile(ui, "Combustível", &format!("{:.1} L", f.fuel), "");
        tile(
            ui,
            "Pista",
            &format!("{:.0} °C", f.track_temp),
            &format!("ar {:.0} °C", f.air_temp),
        );
    });
    ui.add_space(4.0);
    ui.columns(2, |c| {
        card(&mut c[0], |ui| {
            section(ui, "Comandos");
            for (name, v, color) in [("Acelerador", f.throttle, GOOD), ("Freio", f.brake, BAD)] {
                ui.horizontal(|ui| {
                    ui.add_sized([80.0, 18.0], Label::new(name));
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 50.0, 16.0), Sense::hover());
                    meter(ui.painter(), r, v, color);
                    ui.label(format!("{:.0}%", v * 100.0));
                });
            }
            ui.horizontal(|ui| {
                ui.add_sized([80.0, 18.0], Label::new("Volante"));
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 50.0, 16.0), Sense::hover());
                ui.painter().rect_filled(r, 3, RAISED);
                let x = r.center().x + f.steer * (r.width() / 2.0 - 5.0);
                ui.painter()
                    .rect_filled(Rect::from_center_size(pos2(x, r.center().y), vec2(8.0, 16.0)), 3, INK);
            });
        });
        card(&mut c[1], |ui| {
            section(ui, "Pneus e freios");
            Grid::new("pneus").num_columns(5).spacing([18.0, 6.0]).show(ui, |ui| {
                for h in ["", "DE", "DD", "TE", "TD"] {
                    ui.label(dim(h));
                }
                ui.end_row();
                for (name, v, unit) in [
                    ("Pneu", f.tyre_temp, "°C"),
                    ("Pressão", f.tyre_press, "kPa"),
                    ("Freio", f.brake_temp, "°C"),
                ] {
                    ui.label(name);
                    for x in v {
                        ui.label(format!("{x:.0} {unit}"));
                    }
                    ui.end_row();
                }
            });
        });
    });
    ui.add_space(4.0);
    card(ui, |ui| {
        ui.horizontal(|ui| {
            section(ui, "Velocidade na volta atual");
            legend(ui, &[("Você", MINE)]);
        });
        let (r, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), (ui.available_height() - 20.0).clamp(80.0, 260.0)),
            Sense::hover(),
        );
        let p = ui.painter();
        let top = 350.0;
        for v in [100.0, 200.0, 300.0] {
            let y = r.bottom() - v / top * r.height();
            p.line_segment([pos2(r.left() + 40.0, y), pos2(r.right(), y)], Stroke::new(1.0, GRID));
            p.text(
                pos2(r.left() + 34.0, y),
                Align2::RIGHT_CENTER,
                v,
                FontId::proportional(11.0),
                INK2,
            );
        }
        let pts = live
            .trace
            .iter()
            .map(|(d, v)| {
                pos2(
                    r.left() + 40.0 + d / f.track_length.max(1.0) * (r.width() - 40.0),
                    r.bottom() - v / top * r.height(),
                )
            })
            .collect();
        p.add(Shape::line(pts, Stroke::new(2.0, MINE)));
    });
}

pub fn gear(g: i32) -> String {
    match g {
        -1 => "R".into(),
        0 => "N".into(),
        g => g.to_string(),
    }
}
