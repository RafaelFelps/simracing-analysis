mod coaching;
mod corner;
mod guide;
mod live;
mod session;
mod sessions;
mod settings;
mod setups;

use dioxus::html::HasFileData;
pub use dioxus::prelude::*;
pub use sra_core::model::*;

pub use crate::state::{Act, Pair, Route, use_app};
pub use crate::ui::*;
use icons::{ChevronRight, Gauge, GraduationCap, History, Layers, Map, Radio, Settings, SlidersHorizontal, Wrench};

pub fn date(unix: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(unix, 0)
        .single()
        .map(|d| d.format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_default()
}

/// Verde = mais rápido.
pub fn gap_class(d: f32) -> &'static str {
    match d {
        d if d.abs() < 0.0005 => "text-muted-foreground",
        d if d < 0.0 => "text-success",
        _ => "text-destructive",
    }
}

#[component]
pub fn Gap(d: f32, #[props(into, optional)] class: Option<String>) -> Element {
    let extra = class.unwrap_or_default();
    rsx! {
        span { class: "tabular-nums {gap_class(d)} {extra}", "{d:+.3}" }
    }
}

#[component]
pub fn SimBadge(sim: Sim) -> Element {
    let (short, color) = match sim {
        Sim::Lmu => ("LMU", "bg-reference/20 text-[#7db8f5]"),
        Sim::AcEvo => ("EVO", "bg-destructive/20 text-destructive"),
        Sim::Ac => ("AC", "bg-destructive/20 text-destructive"),
        Sim::Ams2 => ("AMS2", "bg-success/20 text-success"),
        Sim::Demo => ("DEMO", "bg-muted text-muted-foreground"),
    };
    rsx! {
        span {
            class: "inline-flex h-6 w-12 shrink-0 items-center justify-center rounded-md text-[11px] font-bold {color}",
            title: "{sim.label()}",
            "{short}"
        }
    }
}

/// "Boxes" ou "Anulada", quando a volta não vale.
#[component]
pub fn LapTag(pit: bool, valid: bool) -> Element {
    match (pit, valid) {
        (true, _) => rsx! { Badge { variant: BadgeVariant::Secondary, "Boxes" } },
        (_, false) => rsx! { Badge { variant: BadgeVariant::Warning, "Anulada" } },
        _ => rsx! {},
    }
}

#[component]
pub fn Title(#[props(into)] title: String, #[props(into)] sub: String, children: Element) -> Element {
    rsx! {
        div { class: "flex items-end justify-between gap-6",
            div {
                h1 { class: "text-2xl font-semibold tracking-tight", "{title}" }
                p { class: "mt-1 text-sm text-muted-foreground", "{sub}" }
            }
            div { class: "flex shrink-0 items-center gap-2", {children} }
        }
    }
}

#[component]
pub fn Empty(#[props(into)] title: String, #[props(into)] hint: String, children: Element) -> Element {
    rsx! {
        div { class: "flex flex-col items-center gap-2 rounded-xl border border-dashed px-6 py-16 text-center",
            p { class: "font-medium", "{title}" }
            p { class: "max-w-lg text-sm text-muted-foreground", "{hint}" }
            div { class: "mt-3 flex gap-2", {children} }
        }
    }
}

/// Caminho de volta: cada item é (texto, destino).
#[component]
pub fn Crumbs(items: Vec<(String, Route)>, #[props(into)] here: String) -> Element {
    let mut app = use_app();
    rsx! {
        nav { class: "flex items-center gap-1.5 text-sm",
            for (name , to) in items {
                button {
                    class: "text-muted-foreground transition-colors hover:text-foreground",
                    onclick: move |_| app.route.set(to),
                    "{name}"
                }
                ChevronRight { class: "size-3.5 text-muted-foreground" }
            }
            span { class: "font-medium", "{here}" }
        }
    }
}

#[component]
pub fn Root() -> Element {
    let ok = use_hook(|| match sra_core::storage::Db::open_default() {
        Ok(db) => {
            crate::state::provide(db);
            None
        }
        Err(e) => Some(format!("{e:#}")),
    });
    match ok {
        None => rsx! { Shell {} },
        Some(e) => rsx! {
            div { class: "p-10", Empty { title: "Não consegui abrir o histórico de voltas", hint: e } }
        },
    }
}

#[component]
fn Shell() -> Element {
    let mut app = use_app();
    let route = app.route;
    crate::scene::use_scene_files(app);
    rsx! {
        div {
            class: "flex h-full",
            ondragover: |e| e.prevent_default(),
            ondrop: move |e| {
                e.prevent_default();
                app.dropped(e.files().iter().map(|f| f.path()).collect());
            },
            Sidebar {}
            // Cada tela começa do topo: a chave recria a área de rolagem. Ela só vale dentro de uma lista.
            for r in [route()] {
            main { key: "{key(r)}", class: "min-w-0 flex-1 overflow-y-auto px-8 py-6",
                match r {
                    Route::Live => rsx! { live::View {} },
                    Route::Sessions => rsx! { sessions::View {} },
                    Route::Session => rsx! { session::View {} },
                    Route::Corner(i) => rsx! { corner::View { index: i } },
                    Route::Coaching => rsx! { coaching::View {} },
                    Route::Guide => rsx! { guide::View {} },
                    Route::Setups => rsx! { setups::View {} },
                    Route::Settings => rsx! { settings::View {} },
                }
            }
            }
        }
        if let Some((text , act)) = app.confirm.read().clone() {
            Dialog { title: "Confirmar exclusão", on_close: move |_| app.confirm.set(None),
                p { class: "text-sm text-muted-foreground", "{text}" }
                div { class: "flex justify-end gap-2",
                    Button { variant: ButtonVariant::Outline, onclick: move |_| app.confirm.set(None), "Cancelar" }
                    Button {
                        variant: ButtonVariant::Destructive,
                        onclick: move |_| {
                            app.confirm.set(None);
                            app.run(act.clone());
                        },
                        "Excluir"
                    }
                }
            }
        }
        div { class: "pointer-events-none fixed bottom-6 right-6 z-50 flex w-96 flex-col gap-2", role: "status",
            for t in app.toasts.read().iter() {
                div {
                    key: "{t.id}",
                    class: "rounded-lg border bg-popover px-4 py-3 text-sm shadow-lg animate-in slide-in-from-right-4 fade-in-0",
                    class: if t.error { "border-destructive/60" },
                    "{t.text}"
                }
            }
        }
    }
}

fn key(r: Route) -> &'static str {
    match r {
        Route::Live => "live",
        Route::Sessions => "sessions",
        Route::Session => "session",
        Route::Corner(_) => "corner",
        Route::Coaching => "coaching",
        Route::Guide => "guide",
        Route::Setups => "setups",
        Route::Settings => "settings",
    }
}

#[component]
fn Sidebar() -> Element {
    let mut app = use_app();
    let route = app.route;
    let at = |r: Route| match (route(), r) {
        (Route::Session | Route::Corner(_), Route::Sessions) => true,
        (a, b) => a == b,
    };
    let icon = "size-4 shrink-0";
    let items = [
        (Route::Live, "Ao vivo", rsx! { Radio { class: icon } }),
        (Route::Sessions, "Sessões", rsx! { History { class: icon } }),
        (Route::Coaching, "Coaching", rsx! { GraduationCap { class: icon } }),
        (Route::Guide, "Guia de pista", rsx! { Map { class: icon } }),
        (Route::Setups, "Setups", rsx! { Wrench { class: icon } }),
        (Route::Settings, "Configurações", rsx! { Settings { class: icon } }),
    ];
    let (sim, on_track) = (app.game)();
    let (dot, state) = match sim {
        Some(_) if on_track => ("bg-success animate-pulse", "Gravando"),
        Some(_) => ("bg-warning", "Fora da pista"),
        None => ("bg-muted-foreground/50", "Aguardando um jogo"),
    };
    rsx! {
        aside { class: "flex w-60 shrink-0 flex-col gap-6 border-r border-sidenav-border bg-sidenav p-3",
            div { class: "flex items-center gap-2.5 px-2 pt-2",
                div { class: "flex size-9 items-center justify-center rounded-lg bg-primary text-primary-foreground",
                    Gauge { class: "size-5" }
                }
                div { class: "leading-tight",
                    p { class: "font-semibold", "SimRacing" }
                    p { class: "text-xs text-muted-foreground", "Analysis" }
                }
            }
            nav { class: "flex flex-1 flex-col gap-1",
                for (r , name , i) in items {
                    button {
                        key: "{name}",
                        aria_current: if at(r) { "page" } else { "false" },
                        class: "flex h-9 items-center gap-2.5 rounded-md px-2.5 text-sm text-sidenav-foreground/70 outline-none transition-colors hover:bg-sidenav-accent hover:text-sidenav-foreground focus-visible:ring-2 focus-visible:ring-sidenav-ring aria-[current=page]:bg-sidenav-accent aria-[current=page]:font-medium aria-[current=page]:text-sidenav-foreground",
                        onclick: move |_| app.route.set(r),
                        {i}
                        "{name}"
                    }
                }
            }
            div { class: "flex flex-col gap-2",
                Button {
                    variant: ButtonVariant::Outline,
                    size: ButtonSize::Sm,
                    class: "w-full justify-start",
                    onclick: move |_| app.edit_overlay(),
                    SlidersHorizontal { class: "size-4" }
                    "Configurar overlay"
                }
                Button {
                    variant: if (app.overlay_on)() { ButtonVariant::Secondary } else { ButtonVariant::Default },
                    size: ButtonSize::Sm,
                    class: "w-full justify-start",
                    onclick: move |_| app.toggle_overlay(),
                    Layers { class: "size-4" }
                    if (app.overlay_on)() { "Desligar overlay" } else { "Ligar overlay" }
                }
            }
            div { class: "flex items-center gap-2.5 rounded-lg border border-sidenav-border px-3 py-2.5",
                span { class: "size-2 shrink-0 rounded-full {dot}" }
                div { class: "min-w-0 leading-tight",
                    p { class: "text-sm", "{state}" }
                    if let Some(s) = sim {
                        p { class: "truncate text-xs text-muted-foreground", "{s.label()}" }
                    }
                }
            }
        }
    }
}
