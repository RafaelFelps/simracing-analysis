//! Lista de sessões: filtros à esquerda, tabela ou cartões à direita.

use super::*;
use icons::{ChevronLeft, ChevronRight, LayoutGrid, List};

const PER_PAGE: usize = 15;

#[derive(Clone, PartialEq)]
struct Row {
    id: i64,
    /// Uma volta qualquer da sessão: jogo, pista, carro e tipo são iguais em todas.
    m: LapMeta,
    best: f32,
    laps: usize,
    clean: usize,
}

/// Uma linha por sessão do piloto. Voltas de rivais e importadas não formam sessão.
fn rows(metas: &[LapMeta]) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    for m in metas.iter().filter(|m| m.kind == LapKind::Own) {
        if out.last().is_none_or(|r| r.id != m.session_id) {
            out.push(Row {
                id: m.session_id,
                m: m.clone(),
                best: f32::INFINITY,
                laps: 0,
                clean: 0,
            });
        }
        let r = out.last_mut().unwrap();
        r.laps += 1;
        if m.clean() {
            r.clean += 1;
            r.best = r.best.min(m.time);
        }
    }
    out
}

#[component]
pub fn View() -> Element {
    let mut app = use_app();
    let mut page = use_signal(|| 0usize);
    let all = rows(&app.metas.read());
    if all.is_empty() {
        return rsx! {
            div { class: "flex flex-col gap-6",
                Title { title: "Suas sessões", sub: "Cada treino, classificação ou corrida vira uma sessão." }
                Empty {
                    title: "Nenhuma volta gravada ainda",
                    hint: "Abra um dos jogos e complete uma volta: a gravação é automática.",
                    Button { onclick: move |_| app.load_demo(), "Carregar demonstração" }
                }
            }
        };
    }
    let f = app.filter.read().clone();
    let now = chrono::Utc::now().timestamp();
    let is = |f: &str, v: &str| f.is_empty() || f == v;
    let mut list: Vec<Row> = all
        .iter()
        .filter(|r| {
            is(&f.sim, r.m.sim.code())
                && is(&f.track, &r.m.track_name())
                && is(&f.class, &r.m.class)
                && is(&f.car, &r.m.car)
                && is(&f.kind, &r.m.session)
                && f.days.parse::<i64>().map_or(true, |d| r.id >= now - d * 86_400)
        })
        .cloned()
        .collect();
    if f.fastest {
        let same = |a: &Row, b: &Row| a.m.same_track(&b.m) && a.m.car == b.m.car;
        let full = list.clone();
        list.retain(|r| r.best.is_finite() && !full.iter().any(|o| same(o, r) && (o.best, o.id) < (r.best, r.id)));
    }
    let pages = list.len().div_ceil(PER_PAGE).max(1);
    let at = page().min(pages - 1);
    let total = list.len();
    let shown: Vec<Row> = list.into_iter().skip(at * PER_PAGE).take(PER_PAGE).collect();
    let count = if total == 1 {
        "1 sessão".into()
    } else {
        format!("{total} sessões")
    };
    let view = |on: bool| {
        if on {
            ButtonVariant::Secondary
        } else {
            ButtonVariant::Ghost
        }
    };
    rsx! {
        div { class: "flex flex-col gap-6",
            Title { title: "Suas sessões", sub: "Escolha uma sessão para ver as voltas, o mapa e onde você perde tempo.",
                Button { variant: view(!f.cards), size: ButtonSize::IconSm, aria_label: "Ver em lista", title: "Lista", onclick: move |_| app.filter.write().cards = false,
                    List { class: "size-4" }
                }
                Button { variant: view(f.cards), size: ButtonSize::IconSm, aria_label: "Ver em cartões", title: "Cartões", onclick: move |_| app.filter.write().cards = true,
                    LayoutGrid { class: "size-4" }
                }
            }
            div { class: "flex items-start gap-6",
                Filters { all: all.clone() }
                div { class: "flex min-w-0 flex-1 flex-col gap-4",
                    if shown.is_empty() {
                        Empty { title: "Nenhuma sessão com estes filtros", hint: "Mude ou limpe os filtros ao lado." }
                    } else if f.cards {
                        div { class: "grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-4",
                            for r in shown {
                                button {
                                    key: "{r.id}",
                                    class: "flex flex-col gap-4 rounded-xl border bg-card p-5 text-left shadow-sm outline-none transition-colors hover:border-primary/60 focus-visible:ring-[3px] focus-visible:ring-ring/50",
                                    onclick: move |_| app.open_session(r.id),
                                    div { class: "flex items-center justify-between",
                                        SimBadge { sim: r.m.sim }
                                        span { class: "text-xs text-muted-foreground", "{date(r.id)}" }
                                    }
                                    div { class: "min-w-0",
                                        p { class: "truncate font-semibold", "{r.m.track_name()}" }
                                        p { class: "truncate text-sm text-muted-foreground", "{r.m.car_name()}" }
                                    }
                                    div { class: "flex items-end justify-between",
                                        span { class: "text-xl font-semibold tabular-nums", "{fmt_time(r.best)}" }
                                        span { class: "text-xs text-muted-foreground", "{r.m.session} · {r.clean}/{r.laps} limpas" }
                                    }
                                }
                            }
                        }
                    } else {
                        div { class: "overflow-hidden rounded-xl border bg-card",
                            Table {
                                TableHeader {
                                    TableRow { class: "hover:bg-transparent",
                                        TableHead { class: "w-20 pl-5", "Jogo" }
                                        TableHead { "Circuito" }
                                        TableHead { "Carro" }
                                        TableHead { "Tipo" }
                                        TableHead { "Voltas" }
                                        TableHead { class: "text-right", "Melhor" }
                                        TableHead { class: "pr-5 text-right", "Data" }
                                    }
                                }
                                TableBody {
                                    for r in shown {
                                        TableRow { key: "{r.id}", class: "cursor-pointer", onclick: move |_| app.open_session(r.id),
                                            TableCell { class: "pl-5", SimBadge { sim: r.m.sim } }
                                            TableCell { class: "font-medium", "{r.m.track_name()}" }
                                            TableCell { class: "text-muted-foreground", "{r.m.car_name()}" }
                                            TableCell { Badge { variant: BadgeVariant::Outline, class: "whitespace-nowrap font-medium", "{r.m.session}" } }
                                            TableCell { class: "whitespace-nowrap tabular-nums",
                                                "{r.laps}"
                                                span { class: "text-muted-foreground", {format!(" · {} {}", r.clean, if r.clean == 1 { "limpa" } else { "limpas" })} }
                                            }
                                            TableCell { class: "whitespace-nowrap text-right font-semibold tabular-nums", "{fmt_time(r.best)}" }
                                            TableCell { class: "whitespace-nowrap pr-5 text-right text-muted-foreground tabular-nums", "{date(r.id)}" }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    div { class: "flex items-center justify-between text-sm text-muted-foreground",
                        "{count}"
                        if pages > 1 {
                            div { class: "flex items-center gap-2",
                                Button { variant: ButtonVariant::Outline, size: ButtonSize::IconSm, aria_label: "Página anterior", disabled: at == 0, onclick: move |_| page.set(at - 1), ChevronLeft { class: "size-4" } }
                                span { class: "tabular-nums", "{at + 1} de {pages}" }
                                Button { variant: ButtonVariant::Outline, size: ButtonSize::IconSm, aria_label: "Próxima página", disabled: at + 1 == pages, onclick: move |_| page.set(at + 1), ChevronRight { class: "size-4" } }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Filters(all: Vec<Row>) -> Element {
    let app = use_app();
    let mut filter = app.filter;
    let f = filter.read().clone();
    let sim = f.sim.clone();
    let options = |name: &str, pick: &dyn Fn(&Row) -> String| {
        let mut v: Vec<String> = all
            .iter()
            .filter(|r| sim.is_empty() || r.m.sim.code() == sim)
            .map(pick)
            .filter(|s| !s.is_empty())
            .collect();
        v.sort();
        v.dedup();
        let first = (String::new(), name.to_string());
        std::iter::once(first)
            .chain(v.into_iter().map(|s| (s.clone(), s)))
            .collect::<Vec<_>>()
    };
    let games = std::iter::once((String::new(), "Todos".to_string()))
        .chain(
            Sim::GAMES
                .into_iter()
                .chain([Sim::Demo])
                .filter(|s| all.iter().any(|r| r.m.sim == *s))
                .map(|s| (s.code().to_string(), s.label().to_string())),
        )
        .collect::<Vec<_>>();
    let days = [
        ("", "Qualquer data"),
        ("7", "Últimos 7 dias"),
        ("30", "Últimos 30 dias"),
        ("90", "Últimos 90 dias"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .to_vec();
    let class = options("Todas", &|r| r.m.class.clone());
    rsx! {
        Card { class: "w-60 shrink-0 gap-4 py-5", size: CardSize::Sm,
            CardContent { class: "flex flex-col gap-4 px-5",
                div { class: "flex items-center justify-between",
                    CardTitle { class: "text-sm", "Filtros" }
                    button {
                        class: "text-xs text-muted-foreground transition-colors hover:text-foreground",
                        onclick: move |_| {
                            let cards = filter.peek().cards;
                            filter.set(crate::state::Filter { cards, ..Default::default() });
                        },
                        "Limpar"
                    }
                }
                Field { label: "Jogo",
                    Select {
                        value: f.sim.clone(),
                        options: games,
                        on_change: move |v| {
                            let (cards, days, fastest) = { let f = filter.peek(); (f.cards, f.days.clone(), f.fastest) };
                            filter.set(crate::state::Filter { sim: v, cards, days, fastest, ..Default::default() });
                        },
                    }
                }
                Field { label: "Circuito",
                    Select { value: f.track.clone(), options: options("Todos", &|r| r.m.track_name()), on_change: move |v| filter.write().track = v }
                }
                if class.len() > 1 {
                    Field { label: "Categoria",
                        Select { value: f.class.clone(), options: class, on_change: move |v| filter.write().class = v }
                    }
                }
                Field { label: "Carro",
                    Select { value: f.car.clone(), options: options("Todos", &|r| r.m.car.clone()), on_change: move |v| filter.write().car = v }
                }
                Field { label: "Tipo de sessão",
                    Select { value: f.kind.clone(), options: options("Todos", &|r| r.m.session.clone()), on_change: move |v| filter.write().kind = v }
                }
                Field { label: "Período",
                    Select { value: f.days.clone(), options: days, on_change: move |v| filter.write().days = v }
                }
                label { class: "flex items-center justify-between gap-3 text-sm",
                    "Só a melhor por carro e pista"
                    Switch { checked: f.fastest, label: "Só a melhor por carro e pista", on_change: move |v| filter.write().fastest = v }
                }
            }
        }
    }
}

#[component]
fn Field(#[props(into)] label: String, children: Element) -> Element {
    rsx! {
        div { class: "flex flex-col gap-1.5",
            span { class: "text-xs font-medium text-muted-foreground", "{label}" }
            {children}
        }
    }
}
