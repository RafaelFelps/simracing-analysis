use super::*;
use serde_json::{Value, json};

/// Nome de cada widget no arquivo de configuração do overlay e na tela.
const WIDGETS: [(&str, &str); 9] = [
    ("Delta", "Diferença para a referência"),
    ("Corner", "Próxima curva"),
    ("Pedals", "Pedais em barra"),
    ("PedalGraph", "Pedais em linha"),
    ("Wheel", "Volante"),
    ("Map", "Mini mapa"),
    ("Tyres", "Pneus"),
    ("Fuel", "Combustível"),
    ("Laps", "Tempos de volta"),
];

#[component]
pub fn View() -> Element {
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
    let mut set = move |key: &str, v: Value| {
        app.set_overlay(key, v);
        cfg.set(app.overlay_cfg());
    };
    let c = cfg.read().clone();
    let widgets = c["widgets"].as_array().cloned().unwrap_or_default();
    let on = |kind: &str| widgets.iter().any(|w| w["kind"] == kind && w["on"] == true);
    let known = |kind: &str| widgets.iter().any(|w| w["kind"] == kind);
    let opacity = c["opacity"].as_f64().unwrap_or(0.7);
    let k = &c["shortcut"];
    let hotkey = match k["key"].as_str() {
        Some(key) => {
            [("ctrl", "Ctrl+"), ("shift", "Shift+"), ("alt", "Alt+")]
                .into_iter()
                .filter(|(f, _)| k[*f] == true)
                .map(|x| x.1)
                .collect::<String>()
                + key
        }
        None => "Ctrl+Alt+O".into(),
    };
    rsx! {
        div { class: "flex max-w-4xl flex-col gap-6",
            Title { title: "Configurações", sub: "Overlay, dados e créditos." }
            Card {
                CardHeader {
                    CardTitle { "Overlay" }
                    CardDescription { "As mudanças valem na hora. O atalho {hotkey} só funciona com o app atual aberto." }
                    CardAction { Button { variant: ButtonVariant::Outline, size: ButtonSize::Sm, onclick: move |_| app.edit_overlay(), "Mover na tela" } }
                }
                CardContent { class: "flex flex-col gap-5",
                    if widgets.is_empty() {
                        p { class: "text-sm text-muted-foreground", "Clique em Mover na tela uma vez: o overlay cria os widgets e eles aparecem aqui." }
                    } else {
                        div { class: "grid grid-cols-2 gap-x-10 gap-y-3",
                            for (kind , name) in WIDGETS.into_iter().filter(|w| known(w.0)) {
                                label { key: "{kind}", class: "flex items-center justify-between text-sm",
                                    "{name}"
                                    Switch {
                                        checked: on(kind),
                                        label: name,
                                        on_change: move |v: bool| {
                                            // Relê: o overlay pode ter mudado a posição neste meio-tempo.
                                            let mut all = app.overlay_cfg()["widgets"].clone();
                                            for w in all.as_array_mut().into_iter().flatten().filter(|w| w["kind"] == kind) {
                                                w["on"] = json!(v);
                                            }
                                            set("widgets", all);
                                        },
                                    }
                                }
                            }
                        }
                    }
                    div { class: "flex items-center gap-4 text-sm",
                        span { class: "w-40 shrink-0", "Opacidade do fundo" }
                        Slider { value: opacity, min: 0.0, max: 1.0, step: 0.05, on_change: move |v| set("opacity", json!(v)) }
                        span { class: "w-12 text-right tabular-nums", "{opacity * 100.0:.0}%" }
                    }
                }
            }
            Card {
                CardHeader {
                    CardTitle { "Demonstração" }
                    CardDescription { "Uma sessão inventada, para conhecer as telas. Ela entra no mesmo histórico das suas voltas." }
                    CardAction { Button { variant: ButtonVariant::Outline, size: ButtonSize::Sm, onclick: move |_| { app.load_demo(); app.info("Demonstração carregada em Sessões"); }, "Carregar" } }
                }
            }
            Card {
                CardHeader {
                    CardTitle { "Sobre esta interface" }
                    CardDescription { "Versão de teste feita com Dioxus e os componentes da rust-ui (rust-ui.com, licença MIT), com a fonte Inter (licença OFL). Usa a mesma gravação, análise e histórico do app atual." }
                }
                CardContent { p { class: "text-xs text-muted-foreground select-text", "Dados em {sra_core::data_dir().display()}" } }
            }
        }
    }
}
