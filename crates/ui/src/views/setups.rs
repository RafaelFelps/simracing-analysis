use super::*;
use icons::{FolderOpen, Trash2, Upload};
use sra_core::setups::{Setup, guess_track, known_tracks};

#[component]
pub fn View() -> Element {
    let mut app = use_app();
    let mut sim = use_signal(String::new);
    let mut search = use_signal(String::new);
    let mut edit = use_signal(|| None::<(i64, String, String)>);
    let all = app.setups.read().clone();
    let empty = all.is_empty();
    let live = app.live.read();
    let now = live.frame.as_ref().zip(live.sim);
    let here = |s: &Setup| {
        now.is_some_and(|(f, sim)| {
            s.sim == sim && !s.track.is_empty() && guess_track(&f.track, std::slice::from_ref(&s.track)).is_some()
        })
    };
    let q = search().to_lowercase();
    let mut rows: Vec<(bool, Setup)> = all
        .into_iter()
        .filter(|s| sim().is_empty() || s.sim.code() == sim())
        .filter(|s| format!("{} {} {}", s.name, s.car, s.track).to_lowercase().contains(&q))
        .map(|s| (here(&s), s))
        .collect();
    rows.sort_by_key(|r| !r.0);
    let games = std::iter::once((String::new(), "Todos os jogos".to_string()))
        .chain(Sim::GAMES.map(|s| (s.code().to_string(), s.label().to_string())))
        .collect::<Vec<_>>();
    let or = |v: &str| if v.is_empty() { "?".to_string() } else { v.to_string() };
    rsx! {
        div { class: "flex flex-col gap-6",
            Title { title: "Setups", sub: "Importe arquivos ou zips que você baixou; o app reconhece jogo, carro e pista e instala na pasta certa.",
                Button {
                    variant: ButtonVariant::Outline,
                    size: ButtonSize::Sm,
                    title: "Os setups do AMS2 não se identificam, então é preciso dizer que são dele",
                    onclick: move |_| if let Some(p) = rfd::FileDialog::new().pick_files() { app.import_setups(p, Some(Sim::Ams2)) },
                    "Importar para AMS2…"
                }
                Button {
                    variant: ButtonVariant::Outline,
                    size: ButtonSize::Sm,
                    onclick: move |_| if let Some(p) = rfd::FileDialog::new().pick_folder() { app.import_setups(vec![p], None) },
                    FolderOpen { class: "size-4" }
                    "Importar pasta…"
                }
                Button {
                    size: ButtonSize::Sm,
                    onclick: move |_| {
                        let d = rfd::FileDialog::new().add_filter("Setups", &["svm", "ini", "carsetup", "zip"]);
                        if let Some(p) = d.pick_files() {
                            app.import_setups(p, None);
                        }
                    },
                    Upload { class: "size-4" }
                    "Importar arquivos…"
                }
            }
            if empty {
                Empty { title: "Sua biblioteca está vazia", hint: "Arraste setups ou zips para esta janela, ou ligue a pasta vigiada em Configurações." }
            } else {
                div { class: "flex gap-3",
                    div { class: "w-56", Select { value: sim(), options: games, on_change: move |v| sim.set(v) } }
                    div { class: "w-80", Input { value: search(), placeholder: "Buscar carro, pista ou nome", on_change: move |v| search.set(v) } }
                }
                div { class: "flex flex-col gap-3",
                    for (now , s) in rows {
                        Card { key: "{s.id}", class: "gap-3 py-4",
                            CardContent { class: "flex items-center gap-4 px-5",
                                SimBadge { sim: s.sim }
                                div { class: "min-w-0 flex-1",
                                    div { class: "flex items-center gap-2",
                                        span { class: "truncate font-medium", "{s.name}" }
                                        if now {
                                            Badge { variant: BadgeVariant::Success, "Para a pista atual" }
                                        }
                                    }
                                    p { class: "truncate text-sm text-muted-foreground", "{or(&s.car)} · {or(&s.track)}" }
                                    match (s.missing(), &s.installed) {
                                        (Some(m), _) => rsx! { p { class: "text-xs text-warning-dark", "Falta informar: {m}" } },
                                        (_, Some(p)) => rsx! { p { class: "truncate text-xs text-muted-foreground", "Instalado em {p.display()}" } },
                                        _ => rsx! { p { class: "text-xs text-muted-foreground", "Não instalado" } },
                                    }
                                }
                                Button {
                                    variant: ButtonVariant::Ghost,
                                    size: ButtonSize::Sm,
                                    onclick: {
                                        let v = (s.id, s.car.clone(), s.track.clone());
                                        move |_| edit.set(Some(v.clone()))
                                    },
                                    "Editar"
                                }
                                Button {
                                    variant: ButtonVariant::Outline,
                                    size: ButtonSize::Sm,
                                    disabled: s.missing().is_some(),
                                    onclick: {
                                        let s = s.clone();
                                        move |_| app.install(s.clone())
                                    },
                                    if s.installed.is_some() { "Reinstalar" } else { "Instalar" }
                                }
                                Button {
                                    variant: ButtonVariant::Ghost,
                                    size: ButtonSize::IconSm,
                                    aria_label: "Excluir setup",
                                    title: "Excluir",
                                    onclick: {
                                        let (id, name) = (s.id, s.name.clone());
                                        move |_| {
                                            let t = format!("Excluir {name} da biblioteca? A cópia instalada no jogo permanece.");
                                            app.confirm.set(Some((t, Act::Setup(id))));
                                        }
                                    },
                                    Trash2 { class: "size-4" }
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some((id , car , track)) = edit() {
            Dialog { title: "Editar setup", on_close: move |_| edit.set(None),
                div { class: "grid grid-cols-2 gap-3",
                    Input { value: car.clone(), placeholder: "Carro", on_change: move |v| if let Some(e) = edit.write().as_mut() { e.1 = v } }
                    Input { value: track.clone(), placeholder: "Pista", on_change: move |v| if let Some(e) = edit.write().as_mut() { e.2 = v } }
                }
                if let Some(s) = app.setups.peek().iter().find(|s| s.id == id) {
                    Known { sim: s.sim, value: track.clone(), on_pick: move |v| if let Some(e) = edit.write().as_mut() { e.2 = v } }
                }
                div { class: "flex justify-end",
                    Button {
                        onclick: move |_| {
                            let found = app.setups.peek().iter().find(|s| s.id == id).cloned();
                            if let Some(mut s) = found {
                                (s.car, s.track) = (car.trim().to_string(), track.trim().to_string());
                                app.save_setup(s);
                            }
                            edit.set(None);
                        },
                        "Salvar"
                    }
                }
            }
        }
    }
}

/// As pistas que o jogo já conhece, para não errar o nome da pasta.
#[component]
fn Known(sim: Sim, value: String, on_pick: EventHandler<String>) -> Element {
    let app = use_app();
    let known = use_hook(|| known_tracks(sim, &app.roots()));
    if known.is_empty() {
        return rsx! {};
    }
    let first = (String::new(), "Escolher uma pista do jogo".to_string());
    let options: Vec<_> = std::iter::once(first)
        .chain(known.iter().map(|k| (k.clone(), k.clone())))
        .collect();
    let value = if known.contains(&value) { value } else { String::new() };
    rsx! { Select { value, options, on_change: move |v| on_pick.call(v) } }
}
