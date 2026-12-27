use super::*;
use crate::app::Confirm;
use anyhow::Result;
use sra_core::service::Live;
use sra_core::setups::{self, Setup};
use sra_core::storage::Db;
use std::path::PathBuf;

#[derive(Default)]
pub struct SetupsView {
    pub list: Vec<Setup>,
    filter: Option<Sim>,
    search: String,
    /// (id, carro, pista) em edição.
    edit: Option<(i64, String, String)>,
}

impl SetupsView {
    pub fn delete(&mut self, db: &Db, id: i64) -> Result<()> {
        if let Some(s) = self.list.iter().find(|s| s.id == id) {
            // Só a cópia da biblioteca; o que já foi instalado no jogo permanece.
            if s.file.starts_with(library()) && s.file.exists() {
                std::fs::remove_file(&s.file)?;
            }
        }
        db.delete_setup(id)?;
        self.list = db.setups()?;
        Ok(())
    }
}

fn library() -> PathBuf {
    sra_core::data_dir().join("setups")
}

pub fn import(app: &mut App, paths: Vec<PathBuf>, hint: Option<Sim>) {
    for p in paths {
        let r = setups::import(&p, hint, &app.roots, &library());
        let Some(found) = app.check(r) else { continue };
        let total = found.len();
        let mut installed = 0;
        for mut s in found {
            if app.settings.auto_install && s.missing().is_none() {
                let r = setups::install(&mut s, &app.roots);
                installed += app.check(r).is_some() as usize;
            }
            let r = app.db.save_setup(&mut s);
            app.check(r);
        }
        app.info(format!("{total} setup(s) importado(s), {installed} instalado(s)"));
    }
    let r = app.db.setups();
    app.setups.list = app.check(r).unwrap_or_default();
}

/// Importa o que aparecer de novo na pasta vigiada.
pub fn watch(app: &mut App) {
    let Some(dir) = app.settings.watch_dir.clone() else {
        return;
    };
    let files = setups::scan(&dir);
    let key = format!("vigia:{}", dir.display());
    let seen: Option<Vec<(PathBuf, u64)>> = app.db.get(&key).ok().flatten();
    if seen.as_ref() == Some(&files) {
        return;
    }
    let r = app.db.put(&key, &files);
    if app.check(r).is_none() {
        return;
    }
    // Na primeira vez, o que já estava na pasta fica de fora.
    let Some(seen) = seen else { return };
    for (p, _) in files.into_iter().filter(|f| !seen.contains(f)) {
        // Zips e .ini de outras coisas são comuns nessa pasta: ignora sem alarde.
        if setups::import(&p, None, &app.roots, &std::env::temp_dir().join("sra-teste-setup")).is_ok() {
            import(app, vec![p], None);
        }
    }
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join("sra-teste-setup"));
}

pub fn show(app: &mut App, ui: &mut Ui, live: &Live) {
    title(
        ui,
        "Setups",
        "Importe arquivos ou zips que você baixou; o app reconhece jogo, carro e pista e instala na pasta certa.",
    );
    ui.horizontal(|ui| {
        if ui.button("Importar arquivos…").clicked()
            && let Some(p) = rfd::FileDialog::new()
                .add_filter("Setups", &["svm", "ini", "carsetup", "zip"])
                .pick_files()
        {
            import(app, p, None);
        }
        if ui.button("Importar pasta…").clicked()
            && let Some(p) = rfd::FileDialog::new().pick_folder()
        {
            import(app, vec![p], None);
        }
        if ui
            .button("Importar para AMS2…")
            .on_hover_text("Os setups do AMS2 não se identificam, então é preciso dizer que são dele")
            .clicked()
            && let Some(p) = rfd::FileDialog::new().pick_files()
        {
            import(app, p, Some(Sim::Ams2));
        }
        ui.separator();
        ComboBox::from_id_salt("sf")
            .selected_text(app.setups.filter.map_or("Todos os jogos", |s| s.label()))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut app.setups.filter, None, "Todos os jogos");
                for s in Sim::GAMES {
                    ui.selectable_value(&mut app.setups.filter, Some(s), s.label());
                }
            });
        ui.add(
            TextEdit::singleline(&mut app.setups.search)
                .hint_text("Buscar carro, pista ou nome")
                .desired_width(220.0),
        );
    });
    if app.setups.list.is_empty() {
        return empty(
            ui,
            "Sua biblioteca está vazia",
            "Arraste setups ou zips para esta janela, ou ligue a pasta vigiada em Configurações.",
        );
    }
    let q = app.setups.search.to_lowercase();
    let now = live.frame.as_ref().zip(live.sim);
    let matches_now = |s: &Setup| {
        now.is_some_and(|(f, sim)| {
            s.sim == sim
                && !s.track.is_empty()
                && setups::guess_track(&f.track, std::slice::from_ref(&s.track)).is_some()
        })
    };
    let mut rows: Vec<Setup> = app
        .setups
        .list
        .iter()
        .filter(|s| app.setups.filter.is_none_or(|f| f == s.sim))
        .filter(|s| format!("{} {} {}", s.name, s.car, s.track).to_lowercase().contains(&q))
        .cloned()
        .collect();
    rows.sort_by_key(|s| !matches_now(s));
    ScrollArea::vertical().show(ui, |ui| {
        for mut s in rows {
            card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&s.name).strong());
                    if matches_now(&s) {
                        ui.label(RichText::new("para a pista atual").color(GOOD_TEXT));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Excluir").clicked() {
                            app.confirm = Some((
                                format!("Excluir {} da biblioteca? A cópia instalada no jogo permanece.", s.name),
                                Confirm::Setup(s.id),
                            ));
                        }
                        if ui.button("Editar").clicked() {
                            app.setups.edit = Some((s.id, s.car.clone(), s.track.clone()));
                        }
                        let b = ui.add_enabled(
                            s.missing().is_none(),
                            Button::new(if s.installed.is_some() {
                                "Reinstalar"
                            } else {
                                "Instalar"
                            }),
                        );
                        if b.on_disabled_hover_text("Edite e informe o que falta").clicked() {
                            let r = setups::install(&mut s, &app.roots);
                            if let Some(to) = app.check(r) {
                                save(app, &mut s);
                                app.info(format!("Instalado em {}", to.display()));
                            }
                        }
                    });
                });
                let or = |v: &str| if v.is_empty() { "?".to_string() } else { v.to_string() };
                ui.label(dim(format!(
                    "{} · carro: {} · pista: {}",
                    s.sim.label(),
                    or(&s.car),
                    or(&s.track)
                )));
                match (&s.installed, s.missing()) {
                    (_, Some(m)) => ui.label(RichText::new(format!("Falta informar: {m}")).color(WARN)),
                    (Some(p), _) => ui.label(dim(format!("Instalado em {}", p.display())).small()),
                    _ => ui.label(dim("Não instalado").small()),
                };
                if app.setups.edit.as_ref().is_some_and(|e| e.0 == s.id) {
                    editor(app, ui, &mut s);
                }
            });
        }
    });
}

fn editor(app: &mut App, ui: &mut Ui, s: &mut Setup) {
    let known = setups::known_tracks(s.sim, &app.roots);
    let Some((_, car, track)) = &mut app.setups.edit else {
        return;
    };
    let mut done = None;
    ui.horizontal(|ui| {
        ui.label("Carro");
        ui.add(TextEdit::singleline(car).desired_width(200.0));
        ui.label("Pista");
        ui.add(TextEdit::singleline(track).desired_width(200.0));
        if !known.is_empty() {
            ComboBox::from_id_salt("pistas")
                .selected_text("Escolher")
                .height(300.0)
                .show_ui(ui, |ui| {
                    for k in &known {
                        if ui.selectable_label(track == k, k).clicked() {
                            *track = k.clone();
                        }
                    }
                });
        }
        if ui.button("Salvar").clicked() {
            done = Some(true);
        }
        if ui.button("Cancelar").clicked() {
            done = Some(false);
        }
    });
    if done == Some(true) {
        (s.car, s.track) = (car.trim().to_string(), track.trim().to_string());
        save(app, s);
    }
    if done.is_some() {
        app.setups.edit = None;
    }
}

fn save(app: &mut App, s: &mut Setup) {
    let r = app.db.save_setup(s);
    app.check(r);
    let r = app.db.setups();
    app.setups.list = app.check(r).unwrap_or_default();
}
