//! Guia de pista: os guias prontos, para estudar antes de correr, e o que sai das suas voltas.

use super::*;
use crate::maps::{CircuitMap, GuideMapView, pace_var};
use crate::state::Track;
use sra_core::analysis::guide_text;
use sra_core::guides::{self, TrackGuide};
use sra_core::live::LiveRef;

#[component]
pub fn View() -> Element {
    let app = use_app();
    let mut open = use_signal(|| {
        // Começa pela pista em que você está ou pela última em que andou.
        let live = app.live.peek();
        let now = live.frame.as_ref().map(|f| (f.track.clone(), f.layout.clone()));
        let last = app.metas.peek().first().map(|m| (m.track.clone(), m.layout.clone()));
        let found = [now, last]
            .into_iter()
            .flatten()
            .find_map(|(t, l)| guides::find(&t, &l));
        found.map_or("monza", |g| g.id).to_string()
    });
    let mut sim = use_signal(String::new);
    let mut search = use_signal(String::new);
    let find = search().trim().to_lowercase();
    let list = |ready: bool| {
        guides::all()
            .iter()
            .filter(|g| g.corners.is_empty() != ready)
            .filter(|g| sim().is_empty() || g.sims.iter().any(|s| s.code() == sim()))
            .filter(|g| g.name.to_lowercase().contains(&find))
            .collect::<Vec<_>>()
    };
    let sims = [("", "Todos"), ("lmu", "LMU"), ("acevo", "EVO"), ("ams2", "AMS2")];
    let Some(g) = guides::all().iter().find(|g| g.id == open()) else {
        return rsx! {};
    };
    rsx! {
        // Aqui só as colunas rolam: o mapa fica parado enquanto você lê as dicas.
        div { class: "flex h-[calc(100vh-3rem)] flex-col gap-5",
            Title { title: "Guia de pista", sub: "Estude a pista antes de correr. Depois da primeira volta limpa, o app soma os seus números." }
            div { class: "flex min-h-0 flex-1 gap-5",
                Card { class: "w-64 shrink-0 gap-3 py-4",
                    CardContent { class: "flex flex-col gap-3 px-4",
                        Tabs { class: "w-full [&>button]:px-1", value: sim(), items: sims.map(|(a, b)| (a.to_string(), b.to_string())).to_vec(), on_change: move |v| sim.set(v) }
                        Input { value: search(), placeholder: "Buscar pista", on_change: move |v| search.set(v) }
                    }
                    div { class: "flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto px-4",
                        for (ready , tracks) in [(true, list(true)), (false, list(false))] {
                            if !ready && !tracks.is_empty() {
                                p { class: "mt-3 px-2.5 pb-1 text-xs text-muted-foreground", "Ainda sem guia" }
                            }
                            for t in tracks {
                                button {
                                    key: "{t.id}",
                                    aria_current: if t.id == open() { "true" } else { "false" },
                                    class: "shrink-0 truncate rounded-md px-2.5 py-1.5 text-left text-sm text-foreground/80 transition-colors hover:bg-accent/60 aria-[current=true]:bg-accent aria-[current=true]:font-medium aria-[current=true]:text-foreground",
                                    onclick: move |_| open.set(t.id.to_string()),
                                    "{t.name}"
                                }
                            }
                        }
                    }
                }
                for id in [g.id] {
                    Detail { key: "{id}", id }
                }
            }
        }
    }
}

/// Um carro por linha, entre as voltas gravadas ou importadas nesta pista.
fn combos(metas: &[LapMeta], g: &TrackGuide) -> Vec<LapMeta> {
    let mut out: Vec<LapMeta> = Vec::new();
    for m in metas.iter().filter(|m| m.kind != LapKind::Rival && m.clean()) {
        let here = guides::find(&m.track, &m.layout).is_some_and(|x| x.id == g.id);
        if here && !out.iter().any(|c| c.same_track(m) && c.car == m.car) {
            out.push(m.clone());
        }
    }
    out
}

#[component]
fn Detail(id: &'static str) -> Element {
    let app = use_app();
    let mut tab = use_signal(|| "guia".to_string());
    let hot = use_signal(|| None::<usize>);
    let Some(g) = guides::all().iter().find(|g| g.id == id) else {
        return rsx! {};
    };
    let combos = combos(&app.metas.read(), g);
    let mut facts = Vec::new();
    if let Some(km) = g.km {
        facts.push(format!("{km:.3} km").replace('.', ","));
    }
    if let Some(n) = g.turns {
        facts.push(format!("{n} curvas"));
        facts.push(
            if g.clockwise {
                "sentido horário"
            } else {
                "sentido anti-horário"
            }
            .into(),
        );
    }
    let mut tabs = vec![("guia".to_string(), "Estudar".to_string())];
    if !combos.is_empty() {
        tabs.push(("voltas".into(), "Minhas voltas".into()));
    }
    rsx! {
        div { class: "flex min-w-0 flex-1 flex-col gap-4",
            div { class: "flex items-center justify-between gap-4",
                div { class: "min-w-0",
                    div { class: "flex items-center gap-2",
                        h2 { class: "truncate text-xl font-semibold", "{g.name}" }
                        for s in g.sims.iter() {
                            SimBadge { sim: *s }
                        }
                    }
                    p { class: "mt-1 text-sm text-muted-foreground", {facts.join(" · ")} }
                }
                if tabs.len() > 1 {
                    Tabs { value: tab(), items: tabs, on_change: move |v| tab.set(v) }
                }
            }
            if tab() == "voltas" && !combos.is_empty() {
                Mine { combos }
            } else {
                div { class: "flex min-h-0 flex-1 gap-5",
                    if let Some(m) = &g.map {
                        Card { class: "w-[46%] shrink-0 self-start py-4",
                            CardContent { class: "flex flex-col gap-3 px-4",
                                GuideMapView {
                                    id: g.id.to_string(),
                                    hot,
                                    h: 460.0,
                                    on_pick: move |i| {
                                        document::eval(&format!("document.getElementById('curva-{i}')?.scrollIntoView({{behavior:'smooth',block:'center'}})"));
                                    },
                                }
                                if !m.note.is_empty() {
                                    p { class: "text-xs text-warning-dark", "{m.note}" }
                                }
                                p { class: "text-xs text-muted-foreground", "Traçado: {m.credit}. Pode diferir da variante do jogo." }
                            }
                        }
                    }
                    if g.corners.is_empty() {
                        div { class: "flex-1",
                            Empty { title: "Ainda não há guia pronto desta pista", hint: "Não achei fonte confiável. Complete uma volta limpa e o app monta um com os seus dados." }
                        }
                    } else {
                        Tips { id, hot }
                    }
                }
            }
        }
    }
}

#[component]
fn Tips(id: &'static str, hot: Signal<Option<usize>>) -> Element {
    let mut hot = hot;
    let Some(g) = guides::all().iter().find(|g| g.id == id) else {
        return rsx! {};
    };
    let side = |s: &str| match s {
        "D" => "direita",
        "E" => "esquerda",
        "D-E" => "direita e esquerda",
        "E-D" => "esquerda e direita",
        "D-E-D" => "direita, esquerda e direita",
        _ => "",
    };
    let sources = match (g.checked, g.sources) {
        (true, s) => format!("Fontes: {s}"),
        (false, "") => "Escrito com conhecimento geral da pista: não achei guia publicado para conferir.".into(),
        (false, s) => {
            format!("Dicas escritas com conhecimento geral da pista. A fonte confirma só parte: {s}")
        }
    };
    rsx! {
        div { class: "flex min-w-0 flex-1 flex-col gap-3 overflow-y-auto pr-2",
            p { class: "text-sm leading-relaxed", "{g.summary}" }
            for (i , c) in g.corners.iter().enumerate() {
                div {
                    key: "{i}",
                    id: "curva-{i}",
                    class: "flex gap-3.5 rounded-lg border bg-card p-4 transition-colors",
                    class: if hot() == Some(i) { "border-foreground/40 bg-accent/40" },
                    onmouseenter: move |_| hot.set(Some(i)),
                    onmouseleave: move |_| hot.set(None),
                    span { class: "flex h-8 min-w-8 items-center justify-center rounded-full border-2 px-1 text-sm font-semibold", style: "border-color:{pace_var(c.pace)}", "{c.number}" }
                    div { class: "flex min-w-0 flex-1 flex-col gap-1.5",
                        div { class: "flex items-baseline gap-2",
                            span { class: "font-semibold", "{c.name}" }
                            span { class: "text-xs text-muted-foreground", {side(c.side)} }
                            span { class: "ml-auto shrink-0 text-xs font-medium", style: "color:{pace_var(c.pace)}", "{c.pace}" }
                            if !c.gear.is_empty() {
                                Badge { variant: BadgeVariant::Secondary, class: "shrink-0", "{c.gear}" }
                            }
                        }
                        if !c.brake.is_empty() {
                            p { class: "text-sm", span { class: "text-muted-foreground", "Freada: " } "{c.brake}" }
                        }
                        if !c.tip.is_empty() {
                            p { class: "text-sm leading-relaxed text-foreground/85", "{c.tip}" }
                        }
                    }
                }
            }
            p { class: "text-xs text-muted-foreground", "Marchas e freadas valem para GT3 e são ponto de partida: ajuste ao seu carro." }
            p { class: "break-words text-xs text-muted-foreground select-text", "{sources}" }
        }
    }
}

#[component]
fn Mine(combos: Vec<LapMeta>) -> Element {
    let mut app = use_app();
    let mut at = use_signal(|| 0usize);
    let list = combos.clone();
    let data = use_memo(move || {
        let r = app.db().reference_for(&list[at().min(list.len() - 1)]);
        let lap = app.check(r).flatten()?;
        let r = LiveRef::new(&lap);
        let texts: Vec<(String, String)> = r
            .corners
            .iter()
            .zip(&r.stats)
            .map(|(c, s)| (c.name.clone(), guide_text(c, s)))
            .collect();
        Some((Track::new(&r.grid, &r.corners), texts, r.meta))
    });
    let options = combos
        .iter()
        .enumerate()
        .map(|(i, c)| {
            (
                i.to_string(),
                format!("{} · {} ({})", c.car, c.track_name(), c.sim.label()),
            )
        })
        .collect::<Vec<_>>();
    let mut hot = use_signal(|| None::<usize>);
    rsx! {
        div { class: "w-96 max-w-full",
            Select { value: at().to_string(), options, on_change: move |v: String| at.set(v.parse().unwrap_or(0)) }
        }
        if let Some((track , texts , m)) = data() {
            div { class: "flex min-h-0 flex-1 gap-5",
                Card { class: "w-1/2 shrink-0 self-start py-4",
                    CardContent { class: "flex flex-col gap-3 px-4",
                        CircuitMap { track, selected: hot(), h: 440.0, on_pick: move |i| hot.set(Some(i)) }
                        p { class: "text-xs text-muted-foreground", "Referência: {m.driver}, {fmt_time(m.time)}, {m.car_name()}" }
                    }
                }
                div { class: "flex min-w-0 flex-1 flex-col gap-3 overflow-y-auto pr-2",
                    for (i , (name , text)) in texts.into_iter().enumerate() {
                        div {
                            key: "{i}",
                            class: "rounded-lg border bg-card p-4",
                            class: if hot() == Some(i) { "border-foreground/40" },
                            onmouseenter: move |_| hot.set(Some(i)),
                            p { class: "font-semibold", "{name}" }
                            p { class: "mt-1 text-sm text-foreground/85", "{text}" }
                        }
                    }
                }
            }
        } else {
            Empty { title: "Sem volta limpa neste carro e pista", hint: "Complete uma volta válida para gerar os seus números." }
        }
    }
}
