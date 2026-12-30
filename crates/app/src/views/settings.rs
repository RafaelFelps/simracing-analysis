use super::*;
use sra_core::hotkey::Hotkey;
use sra_core::overlay::{Kind, OverlayCfg, SCALES};

#[component]
pub fn View() -> Element {
    rsx! {
        div { class: "flex max-w-4xl flex-col gap-6",
            Title { title: "Configurações", sub: "Overlay, setups, dados e créditos." }
            if cfg!(target_os = "linux") {
                Proton {}
            }
            Overlay {}
            SetupFolders {}
            Data {}
            About {}
        }
    }
}

#[component]
fn Overlay() -> Element {
    let mut app = use_app();
    let mut cfg = use_signal(|| app.overlay_cfg());
    // O overlay também grava esta configuração quando você arrasta os widgets.
    use_future(move || async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let new = app.overlay_cfg();
            if *cfg.peek() != new {
                cfg.set(new);
            }
        }
    });
    let mut edit = move |change: &dyn Fn(&mut OverlayCfg)| {
        app.edit_cfg(change);
        cfg.set(app.overlay_cfg());
    };
    let c = cfg.read().clone();
    let (lo, hi) = (*SCALES.start() as f64, *SCALES.end() as f64);
    let [cold, hot] = c.tyre_ideal;
    rsx! {
        Card {
            CardHeader {
                CardTitle { "Overlay" }
                CardDescription { "Funciona com o jogo em janela ou janela sem bordas. As mudanças valem na hora." }
                CardAction { class: "flex gap-2",
                    Button { variant: ButtonVariant::Ghost, size: ButtonSize::Sm, onclick: move |_| edit(&|c| c.reset()), "Restaurar padrão" }
                    Button { variant: ButtonVariant::Outline, size: ButtonSize::Sm, onclick: move |_| app.edit_overlay(), "Mover na tela" }
                }
            }
            CardContent { class: "flex flex-col gap-3 text-sm",
                for w in c.widgets.iter().copied() {
                    Row { key: "{w.kind.label()}", label: w.kind.label(),
                        Switch { checked: w.on, label: w.kind.label(), on_change: move |v| edit(&|c| set(c, w.kind, |w| w.on = v)) }
                        Slider { value: w.scale as f64, min: lo, max: hi, step: 0.05, on_change: move |v: f64| edit(&|c| set(c, w.kind, |w| w.scale = v as f32)) }
                        Amount { text: format!("{:.0}%", w.scale * 100.0) }
                    }
                }
                Separator { class: "my-2" }
                Row { label: "Atalho para mostrar e ocultar",
                    Shortcut { value: c.hotkey.clone(), on_change: move |k: Hotkey| edit(&|c| c.hotkey = k.clone()) }
                }
                Row { label: "Opacidade do fundo",
                    Slider { value: c.opacity as f64, min: 0.0, max: 1.0, step: 0.05, on_change: move |v: f64| edit(&|c| c.opacity = v as f32) }
                    Amount { text: format!("{:.0}%", c.opacity * 100.0) }
                }
                Row { label: "Tempo no gráfico de pedais",
                    Slider { value: c.graph_secs as f64, min: 3.0, max: 20.0, step: 1.0, on_change: move |v: f64| edit(&|c| c.graph_secs = v as f32) }
                    Amount { text: format!("{:.0} s", c.graph_secs) }
                }
                Row { label: "Giro do volante", hint: "Usado no AC e no AMS2. O LMU e o AC EVO informam o giro real.",
                    Slider { value: c.wheel_range as f64, min: 180.0, max: 1080.0, step: 10.0, on_change: move |v: f64| edit(&|c| c.wheel_range = v as f32) }
                    Amount { text: format!("{:.0}°", c.wheel_range) }
                }
                Row { label: "Pneu frio abaixo de", hint: "A faixa boa muda com o carro e o composto.",
                    Slider { value: cold as f64, min: 20.0, max: 120.0, step: 1.0, on_change: move |v: f64| edit(&|c| c.tyre_ideal = [v as f32, c.tyre_ideal[1].max(v as f32 + 1.0)]) }
                    Amount { text: format!("{cold:.0} °C") }
                }
                Row { label: "Pneu quente acima de", hint: "A faixa boa muda com o carro e o composto.",
                    Slider { value: hot as f64, min: 40.0, max: 160.0, step: 1.0, on_change: move |v: f64| edit(&|c| c.tyre_ideal = [c.tyre_ideal[0].min(v as f32 - 1.0), v as f32]) }
                    Amount { text: format!("{hot:.0} °C") }
                }
            }
        }
    }
}

fn set(c: &mut OverlayCfg, kind: Kind, change: impl Fn(&mut sra_core::overlay::Widget)) {
    c.widgets.iter_mut().filter(|w| w.kind == kind).for_each(change);
}

#[component]
fn Row(label: &'static str, #[props(default)] hint: &'static str, children: Element) -> Element {
    rsx! {
        div { class: "flex h-8 items-center gap-4",
            span { class: "w-56 shrink-0", title: "{hint}", "{label}" }
            {children}
        }
    }
}

#[component]
fn Amount(text: String) -> Element {
    rsx! { span { class: "w-16 shrink-0 text-right tabular-nums text-muted-foreground", "{text}" } }
}

/// Mostra o atalho e, clicado, espera a nova combinação.
#[component]
fn Shortcut(value: Hotkey, on_change: EventHandler<Hotkey>) -> Element {
    let mut on = use_app().capturing;
    use_drop(move || on.set(false));
    rsx! {
        div {
            onfocusout: move |_| on.set(false),
            onkeydown: move |e: KeyboardEvent| {
                if !on() {
                    return;
                }
                e.prevent_default();
                let (code, m) = (e.code().to_string(), e.modifiers());
                if code == "Escape" {
                    return on.set(false);
                }
                if let Some(k) = Hotkey::new(m.ctrl(), m.shift(), m.alt(), key_name(&code)) {
                    on_change.call(k);
                    on.set(false);
                }
            },
            Button {
                variant: ButtonVariant::Outline,
                size: ButtonSize::Sm,
                title: "Clique e aperte as teclas. Letras e números precisam de Ctrl ou Alt; Esc cancela.",
                onclick: move |_| on.toggle(),
                if on() { "Aperte a combinação…" } else { "{value.label()}" }
            }
        }
        if on() {
            span { class: "text-xs text-muted-foreground", "Letras e números precisam de Ctrl ou Alt. Esc cancela." }
        }
    }
}

/// "KeyO" e "Digit1" do navegador viram "O" e "1"; F8, Insert e outras já têm o mesmo nome.
fn key_name(code: &str) -> &str {
    let short = code.strip_prefix("Key").or(code.strip_prefix("Digit"));
    short.unwrap_or(code)
}

/// No Linux, o app só enxerga o jogo que abre junto com a ponte.
#[component]
fn Proton() -> Element {
    let exe = std::env::current_exe().unwrap_or_default();
    let launcher = exe.with_file_name("simracing-analysis-game");
    rsx! {
        Card {
            CardHeader {
                CardTitle { "Jogos no Linux" }
                CardDescription {
                    "Para gravar as voltas, cole esta linha na Steam em cada jogo: Propriedades, Geral, Opções de inicialização."
                }
            }
            CardContent { class: "text-sm",
                p { class: "select-text rounded-lg border px-3 py-2", "\"{launcher.display()}\" %command%" }
            }
        }
    }
}

#[component]
fn SetupFolders() -> Element {
    let mut app = use_app();
    let mut now = use_signal(|| (app.settings(), app.roots()));
    let mut edit = move |change: &dyn Fn(&mut sra_core::settings::Settings)| {
        app.edit_settings(change);
        now.set((app.settings(), app.roots()));
    };
    let (s, roots) = now();
    let watched = s.watch_dir.as_ref().map(|d| d.display().to_string());
    rsx! {
        Card {
            CardHeader {
                CardTitle { "Setups" }
                CardDescription { "De onde vêm os setups baixados e para onde eles vão em cada jogo." }
            }
            CardContent { class: "flex flex-col gap-3 text-sm",
                label { class: "flex items-center justify-between gap-4",
                    div { class: "min-w-0",
                        p { "Vigiar uma pasta e importar setups novos" }
                        if let Some(d) = watched.clone() {
                            p { class: "truncate text-xs text-muted-foreground", "{d}" }
                        }
                    }
                    Switch {
                        checked: watched.is_some(),
                        label: "Vigiar uma pasta",
                        on_change: move |v: bool| {
                            let dir = v.then(|| rfd::FileDialog::new().pick_folder()).flatten();
                            edit(&|s| s.watch_dir = dir.clone());
                        },
                    }
                }
                label { class: "flex items-center justify-between gap-4",
                    "Instalar no jogo assim que carro e pista forem reconhecidos"
                    Switch { checked: s.auto_install, label: "Instalar sozinho", on_change: move |v| edit(&|s| s.auto_install = v) }
                }
                Separator { class: "my-2" }
                for sim in Sim::GAMES {
                    div { key: "{sim.code()}", class: "flex items-center gap-4",
                        SimBadge { sim }
                        span { class: "min-w-0 flex-1 truncate text-muted-foreground select-text",
                            {roots.get(&sim).map_or("Pasta não encontrada".to_string(), |p| p.display().to_string())}
                        }
                        Button {
                            variant: ButtonVariant::Outline,
                            size: ButtonSize::Sm,
                            aria_label: "Trocar a pasta do {sim.label()}",
                            onclick: move |_| if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                edit(&|s| { s.roots.insert(sim.code().into(), p.clone()); });
                            },
                            "Trocar"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Data() -> Element {
    let mut app = use_app();
    let demo = app.metas.read().iter().any(|m| m.sim == Sim::Demo);
    let n = app.metas.read().len();
    rsx! {
        Card {
            CardHeader {
                CardTitle { "Dados" }
                CardDescription { class: "select-text", "{n} voltas em {sra_core::data_dir().display()}" }
            }
            CardContent { class: "flex items-center justify-between gap-4 text-sm",
                "Demonstração: uma sessão inventada, para conhecer as telas"
                if demo {
                    Button {
                        variant: ButtonVariant::Outline,
                        size: ButtonSize::Sm,
                        onclick: move |_| app.confirm.set(Some(("Excluir as voltas e treinos de demonstração?".into(), Act::Demo))),
                        "Remover"
                    }
                } else {
                    Button {
                        variant: ButtonVariant::Outline,
                        size: ButtonSize::Sm,
                        onclick: move |_| {
                            app.load_demo();
                            app.info("Demonstração carregada em Sessões");
                        },
                        "Carregar"
                    }
                }
            }
        }
    }
}

/// Obras de terceiros que exigem crédito.
const CREDITS: [(&str, &str, &str); 6] = [
    (
        "Modelo 3D, simplificado e recolorido",
        "BMW M4 GT3, de toddeppe",
        "https://sketchfab.com/3d-models/bmw-m4-gt3-cbf6fd3ea47f41b3aad3f385ee0ee853",
    ),
    (
        "Licença do modelo",
        "CC BY 4.0",
        "https://creativecommons.org/licenses/by/4.0/",
    ),
    (
        "Mapas",
        "© colaboradores do OpenStreetMap (ODbL)",
        "https://www.openstreetmap.org/copyright",
    ),
    ("Mapas", "f1-circuits (MIT)", "https://github.com/bacinger/f1-circuits"),
    ("Componentes da interface", "rust-ui (MIT)", "https://rust-ui.com"),
    ("Fonte", "Inter (OFL)", "https://rsms.me/inter/"),
];

#[component]
fn About() -> Element {
    rsx! {
        Card {
            CardHeader {
                CardTitle { "Sobre" }
                CardDescription { {concat!("SimRacing Analysis ", env!("CARGO_PKG_VERSION"))} }
            }
            CardContent { class: "flex flex-col gap-1.5 text-sm",
                for (what , who , link) in CREDITS {
                    p { key: "{who}", class: "text-muted-foreground",
                        "{what}: "
                        a { class: "text-foreground underline underline-offset-4 hover:text-primary", href: "{link}", "{who}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_keys_become_shortcuts() {
        let press = |code| Hotkey::new(true, false, true, key_name(code)).map(|k| k.label());
        assert_eq!(press("KeyP").unwrap(), "Ctrl+Alt+P");
        assert_eq!(press("Digit7").unwrap(), "Ctrl+Alt+7");
        assert_eq!(press("F9").unwrap(), "Ctrl+Alt+F9");
        assert!(press("ControlLeft").is_none() && press("Space").is_none());
        assert!(Hotkey::new(false, false, false, key_name("KeyP")).is_none());
    }
}
