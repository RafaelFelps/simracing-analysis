use super::corner::Meter;
use super::session::Stat;
use super::*;
use crate::charts::{path, use_width};
use icons::TriangleAlert;

pub fn gear(g: i32) -> String {
    match g {
        -1 => "R".into(),
        0 => "N".into(),
        g => g.to_string(),
    }
}

#[component]
pub fn View() -> Element {
    let mut app = use_app();
    let live = app.live.read();
    let (Some(f), Some(sim)) = (&live.frame, live.sim) else {
        return rsx! {
            div { class: "flex flex-col gap-6",
                Title { title: "Ao vivo", sub: "O que o jogo está informando agora." }
                Empty {
                    title: "Aguardando um jogo",
                    hint: "Le Mans Ultimate, Assetto Corsa EVO, Automobilista 2 e Assetto Corsa são detectados sozinhos. No Automobilista 2, ligue antes a memória compartilhada \"Project CARS 2\" nas opções de sistema.",
                    Button { variant: ButtonVariant::Outline, onclick: move |_| app.set_demo(true), "Ver demonstração ao vivo" }
                }
            }
        };
    };
    let warn = if f.track_length < 100.0 {
        Some(
            "Este modo não tem voltas (como o Free Roam do AC EVO), então nada é gravado. Use treino, classificação ou corrida em um circuito.",
        )
    } else if !f.live {
        Some("Fora da pista ou em pausa: a gravação continua quando você voltar.")
    } else {
        None
    };
    let rpm = if f.max_rpm > 0.0 { f.rpm / f.max_rpm } else { 0.0 };
    let wheel = (50.0 + f.steer * 50.0).clamp(0.0, 100.0);
    let points: Vec<(f32, f32)> = live.trace.clone();
    rsx! {
        div { class: "flex flex-col gap-5",
            Title { title: track_label(&f.track, &f.layout), sub: "{sim.label()} · {car_label(&f.car, &f.class)} · {f.session}",
                if (app.demo)() {
                    Button { variant: ButtonVariant::Outline, size: ButtonSize::Sm, onclick: move |_| app.set_demo(false), "Encerrar demonstração" }
                }
            }
            if let Some(t) = warn {
                p { class: "flex items-center gap-2 rounded-md bg-warning-light px-3 py-2 text-sm text-warning-dark",
                    TriangleAlert { class: "size-4 shrink-0" }
                    "{t}"
                }
            }
            div { class: "grid grid-cols-[3fr_2fr] gap-5",
                Card {
                    CardContent { class: "flex flex-col gap-5",
                        div { class: "flex items-end justify-between",
                            div {
                                p { class: "text-sm text-muted-foreground",
                                    "Volta {f.lap_number}"
                                    if !f.lap_valid {
                                        span { class: "ml-2 text-warning-dark", "anulada" }
                                    }
                                }
                                p { class: "mt-1 text-5xl font-semibold tracking-tight tabular-nums", "{fmt_time(f.lap_time)}" }
                            }
                            div { class: "flex items-end gap-6 tabular-nums",
                                div { class: "text-right",
                                    p { class: "text-5xl font-semibold", "{f.speed * 3.6:.0}" }
                                    p { class: "text-xs text-muted-foreground", "km/h" }
                                }
                                div { class: "flex size-20 items-center justify-center rounded-xl bg-muted text-5xl font-bold", "{gear(f.gear)}" }
                            }
                        }
                        div { class: "h-2.5 overflow-hidden rounded-full bg-muted",
                            div { class: "h-full rounded-full", class: if rpm > 0.95 { "bg-destructive" } else { "bg-primary" }, style: "width:{rpm.clamp(0.0, 1.0) * 100.0:.0}%" }
                        }
                        div { class: "grid grid-cols-4 gap-3",
                            Stat { label: "Última volta", value: fmt_time(f.last_lap) }
                            Stat { label: "Combustível", value: "{f.fuel:.1} L" }
                            Stat { label: "Pista", value: "{f.track_temp:.0} °C" }
                            Stat { label: "Ar", value: "{f.air_temp:.0} °C" }
                        }
                    }
                }
                Card {
                    CardContent { class: "flex flex-1 flex-col justify-between gap-4",
                        for (name , v , color) in [("Acelerador", f.throttle, "bg-success"), ("Freio", f.brake, "bg-destructive")] {
                            div { class: "flex flex-col gap-2",
                                div { class: "flex justify-between text-sm", span { "{name}" } span { class: "tabular-nums text-muted-foreground", "{v * 100.0:.0}%" } }
                                Meter { value: v, color, label: name }
                            }
                        }
                        div { class: "flex flex-col gap-2",
                            span { class: "text-sm", "Volante" }
                            div { class: "relative h-2 rounded-full bg-background",
                                div { class: "absolute top-1/2 h-4 w-1.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-foreground", style: "left:{wheel:.1}%" }
                            }
                        }
                        table { class: "w-full text-sm",
                            thead { tr { class: "text-xs text-muted-foreground",
                                for h in ["", "DE", "DD", "TE", "TD"] {
                                    th { class: "pb-1 text-right font-medium first:text-left", "{h}" }
                                }
                            } }
                            tbody {
                                for (name , v) in [("Pneu °C", f.tyre_temp), ("Pressão kPa", f.tyre_press), ("Freio °C", f.brake_temp)] {
                                    tr {
                                        td { class: "py-1 text-muted-foreground", "{name}" }
                                        for x in v {
                                            td { class: "py-1 text-right tabular-nums", "{x:.0}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Card {
                CardHeader { CardTitle { "Velocidade na volta atual" } }
                CardContent { Trace { points, len: f.track_length.max(1.0) } }
            }
        }
    }
}

#[component]
fn Trace(points: Vec<(f32, f32)>, len: f32) -> Element {
    let (w, measure) = use_width(900.0);
    let w = w();
    const H: f64 = 200.0;
    let y = |v: f32| H - v as f64 / 350.0 * H;
    let step = (points.len() / 1200).max(1);
    let line = path(
        points
            .iter()
            .step_by(step)
            .map(|p| (40.0 + (p.0 / len) as f64 * (w - 40.0), y(p.1))),
    );
    rsx! {
        div { onresize: measure,
            svg { width: "{w}", height: "{H}", class: "block",
                for v in [100.0, 200.0, 300.0] {
                    line { x1: "40", x2: "{w}", y1: "{y(v):.1}", y2: "{y(v):.1}", stroke: "var(--grid)" }
                    text { x: "32", y: "{y(v) + 4.0:.1}", text_anchor: "end", font_size: "11", fill: "var(--muted-foreground)", "{v}" }
                }
                path { d: "{line}", fill: "none", stroke: "var(--mine)", stroke_width: "2", stroke_linejoin: "round" }
            }
        }
    }
}
