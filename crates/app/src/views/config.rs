use super::*;
use crate::app::Confirm;

pub fn show(app: &mut App, ui: &mut Ui) {
    title(ui, "Configurações", "");
    ScrollArea::vertical().show(ui, |ui| {
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, "Overlay");
            ui.label(dim("Funciona com o jogo em janela ou janela sem bordas. Em tela cheia exclusiva o Windows não mostra janelas por cima."));
            let mut c = app.overlay_cfg.clone();
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut c.delta, "Diferença para a referência");
                ui.checkbox(&mut c.corner, "Próxima curva");
                ui.checkbox(&mut c.pedals, "Pedais");
                ui.checkbox(&mut c.map, "Mini mapa");
            });
            ui.horizontal(|ui| {
                ui.label("Tamanho");
                ui.add(Slider::new(&mut c.scale, 0.7..=2.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
                ui.label("Opacidade do fundo");
                ui.add(Slider::new(&mut c.opacity, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)));
            });
            ui.checkbox(&mut c.moving, "Mover: arraste o overlay com o mouse e desmarque para travar");
            if c != app.overlay_cfg {
                app.overlay_cfg = c;
                app.save_overlay_cfg();
            }
        });
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, "Setup Manager");
            ui.horizontal(|ui| {
                let mut on = app.settings.watch_dir.is_some();
                if ui.checkbox(&mut on, "Vigiar uma pasta e importar setups novos").changed() {
                    app.settings.watch_dir = on.then(|| rfd::FileDialog::new().pick_folder()).flatten();
                    app.save_settings();
                }
                if let Some(d) = &app.settings.watch_dir {
                    ui.label(dim(d.display().to_string()));
                }
            });
            if ui.checkbox(&mut app.settings.auto_install, "Instalar no jogo assim que carro e pista forem reconhecidos").changed() {
                app.save_settings();
            }
            ui.add_space(6.0);
            ui.label("Pastas de setups");
            for sim in Sim::GAMES {
                ui.horizontal(|ui| {
                    ui.add_sized([140.0, 20.0], Label::new(sim.label()));
                    if ui.small_button("Trocar").clicked()
                        && let Some(p) = rfd::FileDialog::new().pick_folder()
                    {
                        app.settings.roots.insert(sim.code().into(), p);
                        app.save_settings();
                        app.refresh_roots();
                    }
                    match app.roots.get(&sim) {
                        Some(p) => ui.label(dim(p.display().to_string())),
                        None => ui.label(dim("não encontrada")),
                    };
                });
            }
        });
        ui.add_space(4.0);
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, "Dados");
            ui.label(dim(format!("{} voltas em {}", app.metas.len(), sra_core::data_dir().display())));
            ui.horizontal(|ui| {
                if ui.button("Carregar demonstração").clicked() {
                    app.load_demo();
                    app.info("Sessão de demonstração carregada");
                }
                if ui.button("Remover demonstração").clicked() {
                    app.confirm = Some(("Excluir as voltas e treinos de demonstração?".into(), Confirm::Demo));
                }
            });
        });
    });
}
