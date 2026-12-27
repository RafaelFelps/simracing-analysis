use super::*;
use icons::{Check, Trash2};
use sra_core::coaching::Step;

#[component]
pub fn View() -> Element {
    let mut app = use_app();
    let flows = app.flows.read().clone();
    rsx! {
        div { class: "flex flex-col gap-6",
            Title { title: "Coaching", sub: "Uma curva por vez. A etapa conclui quando você cumpre a meta em 3 das últimas 5 voltas limpas." }
            if flows.is_empty() {
                Empty { title: "Nenhum treino criado", hint: "Abra uma sessão e clique em Criar treino: as suas 3 piores curvas viram etapas.",
                    Button { onclick: move |_| app.route.set(Route::Sessions), "Ver sessões" }
                }
            }
            for (i , f) in flows.into_iter().enumerate() {
                Card { key: "{f.created_at}-{i}",
                    CardHeader {
                        CardTitle { "{track_label(&f.track, &f.layout)}" }
                        CardDescription { "{f.sim.label()} · {f.car}" }
                        CardAction {
                            Button {
                                variant: ButtonVariant::Ghost,
                                size: ButtonSize::IconSm,
                                title: "Excluir treino",
                                aria_label: "Excluir treino",
                                onclick: move |_| app.confirm.set(Some(("Excluir este treino e seu progresso?".into(), Act::Flow(i)))),
                                Trash2 { class: "size-4" }
                            }
                        }
                    }
                    CardContent { class: "flex flex-col gap-4",
                        if f.current().is_none() {
                            p { class: "rounded-md bg-success-light px-3 py-2 text-sm text-success-dark",
                                "Treino concluído. Compare com uma referência mais rápida para criar o próximo."
                            }
                        }
                        div { class: "grid gap-4 lg:grid-cols-3",
                            for (k , s) in f.steps.iter().enumerate() {
                                StepCard { key: "{k}", n: k + 1, state: state(s, f.current() == Some(k)), step: crate::state::Same::new(s.clone()) }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 0 = depois, 1 = em treino, 2 = concluída.
fn state(s: &Step, current: bool) -> u8 {
    if s.done { 2 } else { current as u8 }
}

#[component]
fn StepCard(n: usize, state: u8, step: crate::state::Same<Step>) -> Element {
    let s = &step;
    let recent = &s.attempts[s.attempts.len().saturating_sub(12)..];
    let top = recent.iter().copied().fold(s.baseline, f32::max).max(0.01);
    let target = s.target / top * 100.0;
    rsx! {
        div { class: "flex flex-col gap-3 rounded-lg border bg-muted/40 p-4", class: if state == 1 { "border-primary/70" }, class: if state == 0 { "opacity-70" },
            div { class: "flex items-center justify-between gap-2",
                div { class: "flex items-center gap-2.5",
                    span { class: "flex size-7 items-center justify-center rounded-full bg-secondary text-sm font-semibold", class: if state == 2 { "bg-success-light text-success-dark" },
                        if state == 2 {
                            Check { class: "size-4" }
                        } else {
                            "{n}"
                        }
                    }
                    span { class: "font-semibold", {format!("Curva {}", s.corner.trim_start_matches('C'))} }
                }
                match state {
                    2 => rsx! { Badge { variant: BadgeVariant::Success, "Concluída" } },
                    1 => rsx! { Badge { "Em treino" } },
                    _ => rsx! { Badge { variant: BadgeVariant::Outline, "Depois" } },
                }
            }
            p { class: "text-sm leading-relaxed", "{s.tip}" }
            if !s.causes.is_empty() {
                ul { class: "flex flex-col gap-1 text-sm text-muted-foreground",
                    for c in s.causes.iter().take(3) {
                        li { "{c}" }
                    }
                }
            }
            div { class: "mt-auto grid grid-cols-2 gap-3 pt-1",
                super::session::Stat { label: "Perda inicial", value: "{s.baseline:.2} s" }
                super::session::Stat { label: "Meta, no máximo", value: "{s.target:.2} s" }
            }
            if !recent.is_empty() {
                div { class: "flex flex-col gap-1.5",
                    div { class: "relative flex h-16 items-end gap-1",
                        for (i , a) in recent.iter().enumerate() {
                            div {
                                key: "{i}",
                                class: "min-h-0.5 flex-1 rounded-t-sm bg-mine",
                                class: if *a > s.target { "opacity-40" },
                                style: "height:{(a / top * 100.0).clamp(2.0, 100.0):.0}%",
                                title: "{a:+.2} s",
                            }
                        }
                        div { class: "absolute inset-x-0 border-t border-dashed border-foreground/70", style: "bottom:{target:.0}%" }
                    }
                    p { class: "text-xs text-muted-foreground", "{s.recent_hits()} de {Step::needed()} acertos nas últimas 5 voltas. A linha é a meta." }
                }
            } else if state == 1 {
                p { class: "text-xs text-muted-foreground", "As próximas voltas limpas neste carro e pista contam sozinhas." }
            }
        }
    }
}
