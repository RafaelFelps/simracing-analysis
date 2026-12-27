use super::*;
use crate::app::Confirm;
use crate::overlay::{OverlayCfg, settings};

pub fn show(app: &mut App, ui: &mut Ui) {
    title(ui, "Configurações", "");
    ScrollArea::vertical().show(ui, |ui| {
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            section(ui, "Overlay");
            ui.label(dim("Funciona com o jogo em janela ou janela sem bordas. Em tela cheia exclusiva o Windows não mostra janelas por cima."));
            let old = OverlayCfg::load(&app.db);
            let mut c = old.clone();
            settings(ui, &mut c);
            ui.horizontal(|ui| {
                if ui.button(if c.moving { "Fixar widgets" } else { "Configurar sobre o jogo" }).clicked() {
                    c.moving = !c.moving;
                }
                if ui.button("Restaurar padrão").clicked() {
                    c.reset();
                }
            });
            if c != old {
                app.save_overlay_cfg(&c);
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
