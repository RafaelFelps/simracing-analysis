//! Uma sessão: suas voltas, o mapa com o tempo perdido em cada curva e as escolhas de
//! volta e referência, que valem também para a página da curva.

use super::*;
use crate::charts::LapTimes;
use crate::maps::CircuitMap;
use icons::{ChevronDown, Download, Target, Trash2, TriangleAlert};
use sra_core::analysis::summarize;

#[component]
pub fn View() -> Element {
    let mut app = use_app();
    let Some(p) = (app.pair)() else {
        return rsx! {
            Empty { title: "Esta sessão não tem mais voltas", hint: "Volte para a lista de sessões.",
                Button { onclick: move |_| app.route.set(Route::Sessions), "Ver sessões" }
            }
        };
    };
    let laps = app.session_laps(p.mine.session_id);
    rsx! {
        div { class: "flex flex-col gap-5",
            Header { pair: p.clone(), crumbs: vec![("Sessões".to_string(), Route::Sessions)], here: "Sessão" }
            div { class: "grid grid-cols-[minmax(22rem,5fr)_minmax(0,7fr)] items-start gap-5",
                div { class: "flex flex-col gap-5",
                    Overview { pair: p.clone() }
                    Laps { pair: p.clone(), laps }
                }
                div { class: "flex min-w-0 flex-col gap-5",
                    Card {
                        CardHeader {
                            CardTitle { "Onde você ganha e perde tempo" }
                            CardDescription { "Vermelho é tempo perdido para a referência, verde é ganho. Clique em uma curva para analisar." }
                        }
                        CardContent {
                            CircuitMap { track: p.track.clone(), losses: Some(p.losses.clone()), h: 400.0, on_pick: move |i| app.route.set(Route::Corner(Some(i))) }
                        }
                    }
                    Corners { pair: p.clone() }
                }
            }
        }
    }
}

/// Título da página com os seletores de volta e referência.
#[component]
pub fn Header(pair: Pair, crumbs: Vec<(String, Route)>, #[props(into)] here: String) -> Element {
    let mut pick = use_signal(|| None::<bool>);
    let (m, r) = (&pair.mine, &pair.reference);
    let refer = match r.kind {
        LapKind::Own => format!("Sua volta {}", r.lap_number),
        _ => r.driver.clone(),
    };
    rsx! {
        div { class: "flex flex-wrap items-center justify-between gap-4",
            div { class: "flex min-w-0 flex-col gap-1.5",
                Crumbs { items: crumbs, here }
                div { class: "flex items-center gap-3",
                    SimBadge { sim: m.sim }
                    h1 { class: "truncate text-xl font-semibold tracking-tight", "{m.track_name()}" }
                }
                p { class: "text-sm text-muted-foreground", "{m.car_name()} · {m.session} · {date(m.session_id)}" }
            }
            div { class: "flex gap-3",
                LapButton { color: "bg-mine", label: "Sua volta", name: "Volta {m.lap_number}", time: m.time, onclick: move |_| pick.set(Some(true)) }
                LapButton { color: "bg-reference", label: "Referência", name: refer, time: r.time, onclick: move |_| pick.set(Some(false)) }
            }
        }
        if let Some(mine) = pick() {
            Picker { pair: pair.clone(), mine, on_close: move |_| pick.set(None) }
        }
    }
}

#[component]
fn LapButton(color: &'static str, label: &'static str, name: String, time: f32, onclick: EventHandler<()>) -> Element {
    rsx! {
        button {
            class: "flex w-72 items-center gap-3 rounded-lg border bg-card px-3 py-2 text-left shadow-xs outline-none transition-colors hover:bg-accent/60 focus-visible:ring-[3px] focus-visible:ring-ring/50",
            onclick: move |_| onclick.call(()),
            span { class: "h-9 w-1 shrink-0 rounded-full {color}" }
            span { class: "min-w-0 flex-1 leading-tight",
                span { class: "block text-xs text-muted-foreground", "{label}" }
                span { class: "block truncate text-sm font-medium", "{name}" }
            }
            span { class: "font-semibold tabular-nums", "{fmt_time(time)}" }
            ChevronDown { class: "size-4 shrink-0 text-muted-foreground" }
        }
    }
}

#[component]
fn Overview(pair: Pair) -> Element {
    let mut app = use_app();
    let (m, r) = (pair.mine.clone(), pair.reference.clone());
    let session = m.session_id;
    let summary = use_memo(move || {
        let ids: Vec<i64> = app.session_laps(session).iter().map(|m| m.id).collect();
        let db = app.db();
        let laps: Vec<Lap> = ids.into_iter().filter_map(|i| db.lap(i).ok()).collect();
        // `Summary` não se compara: a tela só precisa destes números.
        summarize(&laps).map(|s| (s.best, s.theoretical, s.average, s.spread, s.clean, s.tips))
    });
    let alone = m.id == r.id;
    let warn = if alone {
        Some("Ainda não há outra volta nesta pista para comparar. Importe uma volta ou complete mais uma.")
    } else if !r.valid {
        Some("A referência é uma volta anulada: use como ideia, não como meta.")
    } else {
        None
    };
    let count = app.session_laps(session).len();
    let air = (m.air_temp != 0.0 || m.track_temp != 0.0)
        .then(|| format!("Ar {:.0}° · Pista {:.0}°", m.air_temp, m.track_temp));
    let lap = m.clone();
    let (id, time) = (m.id, m.time);
    rsx! {
        Card {
            CardContent { class: "flex flex-col gap-4",
                div { class: "flex items-start justify-between gap-3",
                    div {
                        p { class: "text-sm text-muted-foreground", "Volta {m.lap_number}" }
                        div { class: "mt-1 flex items-baseline gap-3",
                            span { class: "text-4xl font-semibold tracking-tight tabular-nums", "{fmt_time(m.time)}" }
                            if !alone {
                                Gap { d: m.time - r.time, class: "text-base font-medium" }
                            }
                        }
                        div { class: "mt-2 flex items-center gap-2 text-xs text-muted-foreground",
                            LapTag { pit: m.pit, valid: m.valid }
                            if let Some(a) = air {
                                "{a}"
                            }
                        }
                    }
                    div { class: "flex gap-1",
                        Button { variant: ButtonVariant::Ghost, size: ButtonSize::IconSm, title: "Exportar esta volta", aria_label: "Exportar esta volta", onclick: move |_| app.export_lap(&lap), Download { class: "size-4" } }
                        Button {
                            variant: ButtonVariant::Ghost,
                            size: ButtonSize::IconSm,
                            title: "Excluir esta volta",
                            aria_label: "Excluir esta volta",
                            onclick: move |_| {
                                let t = format!("Excluir a volta de {}? Não dá para desfazer.", fmt_time(time));
                                app.confirm.set(Some((t, Act::Lap(id))));
                            },
                            Trash2 { class: "size-4" }
                        }
                    }
                }
                if let Some(t) = warn {
                    p { class: "flex items-start gap-2 rounded-md bg-warning-light px-3 py-2 text-sm text-warning-dark",
                        TriangleAlert { class: "mt-0.5 size-4 shrink-0" }
                        "{t}"
                    }
                }
                div { class: "flex gap-2",
                    Button { size: ButtonSize::Sm, disabled: alone, title: "Transforma as 3 piores curvas desta volta em etapas de coaching", onclick: move |_| app.start_flow(),
                        Target { class: "size-4" }
                        "Criar treino"
                    }
                    Button { variant: ButtonVariant::Outline, size: ButtonSize::Sm, onclick: move |_| app.route.set(Route::Corner(None)), "Volta inteira" }
                }
                Separator {}
                if let Some((best , ideal , average , spread , clean , tips)) = summary() {
                    div { class: "grid grid-cols-2 gap-3",
                        Stat { label: "Melhor da sessão", value: fmt_time(best) }
                        Stat { label: "Melhor teórico", value: fmt_time(ideal) }
                        if clean > 1 {
                            Stat { label: "Média das limpas", value: fmt_time(average) }
                            Stat { label: "Regularidade", value: "±{spread:.2} s" }
                        }
                    }
                    if !tips.is_empty() {
                        ul { class: "flex flex-col gap-1.5 text-sm text-muted-foreground",
                            for t in tips {
                                li { "{t}" }
                            }
                        }
                    }
                } else {
                    p { class: "text-sm text-muted-foreground", "Sem voltas limpas nesta sessão para resumir." }
                }
                button {
                    class: "w-fit text-xs text-muted-foreground transition-colors hover:text-destructive",
                    onclick: move |_| {
                        let t = format!("Excluir esta sessão e suas {count} voltas? Não dá para desfazer.");
                        app.confirm.set(Some((t, Act::Session(session))));
                    },
                    "Excluir a sessão"
                }
            }
        }
    }
}

#[component]
pub fn Stat(#[props(into)] label: String, #[props(into)] value: String) -> Element {
    rsx! {
        div { class: "rounded-lg bg-muted/60 px-3 py-2.5",
            p { class: "text-xs text-muted-foreground", "{label}" }
            p { class: "mt-0.5 text-lg font-semibold tabular-nums", "{value}" }
        }
    }
}

#[component]
fn Laps(pair: Pair, laps: Vec<LapMeta>) -> Element {
    let mut app = use_app();
    let (mine, refer) = (pair.mine.id, pair.reference.time);
    let best = laps
        .iter()
        .filter(|m| m.clean())
        .map(|m| m.time)
        .fold(f32::INFINITY, f32::min);
    rsx! {
        Card {
            CardHeader {
                CardTitle { "Voltas da sessão" }
                CardDescription { "A linha azul é a referência. Bolinha vazia: anulada ou boxes." }
            }
            CardContent { class: "flex flex-col gap-4",
                if laps.len() > 1 {
                    LapTimes { laps: laps.clone(), mine, reference: refer, on_pick: move |id| app.analyze(id) }
                }
                Table {
                    TableHeader { class: "bg-transparent",
                        TableRow { class: "hover:bg-transparent",
                            TableHead { "Volta" }
                            TableHead { "Tempo" }
                            TableHead { "Dif. para ref." }
                            TableHead {}
                        }
                    }
                    TableBody {
                        for m in laps {
                            TableRow {
                                key: "{m.id}",
                                class: "cursor-pointer",
                                data_state: if m.id == mine { "selected" } else { "" },
                                onclick: move |_| app.analyze(m.id),
                                TableCell { class: "font-medium", "{m.lap_number}" }
                                TableCell { class: "tabular-nums", "{fmt_time(m.time)}" }
                                TableCell { Gap { d: m.time - refer } }
                                TableCell { class: "text-right",
                                    if m.clean() && m.time == best {
                                        Badge { variant: BadgeVariant::Success, "Melhor" }
                                    }
                                    LapTag { pit: m.pit, valid: m.valid }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn Corners(pair: Pair) -> Element {
    let mut app = use_app();
    let c = &pair.cmp;
    let worst = pair.losses.iter().fold(0.05f32, |a, l| a.max(l.abs()));
    let rows: Vec<_> = c
        .corners
        .iter()
        .enumerate()
        .map(|(i, k)| {
            let time = c.mine.t[k.seg.1] - c.mine.t[k.seg.0];
            let cause = c.killers.iter().find(|x| x.corner == i && x.loss > 0.02);
            let cause = cause.and_then(|x| x.causes.first().cloned()).unwrap_or_default();
            (
                i,
                if k.right { "direita" } else { "esquerda" },
                time,
                pair.losses[i],
                cause,
            )
        })
        .collect();
    rsx! {
        Card {
            CardHeader { CardTitle { "Curva a curva" } }
            CardContent {
                Table {
                    TableHeader { class: "bg-transparent",
                        TableRow { class: "hover:bg-transparent",
                            TableHead { "Curva" }
                            TableHead { "Tempo" }
                            TableHead { class: "xl:w-44", "Dif. para ref." }
                            TableHead { "Principal causa" }
                            TableHead { class: "hidden xl:table-cell" }
                        }
                    }
                    TableBody {
                        for (i , side , time , loss , cause) in rows {
                            TableRow { key: "{i}", class: "cursor-pointer", onclick: move |_| app.route.set(Route::Corner(Some(i))),
                                TableCell { class: "whitespace-nowrap",
                                    span { class: "font-medium", "{i + 1}" }
                                    span { class: "ml-2 text-xs text-muted-foreground", "{side}" }
                                }
                                TableCell { class: "tabular-nums", "{time:.3}" }
                                TableCell {
                                    div { class: "flex items-center gap-3",
                                        Gap { d: loss, class: "w-14" }
                                        // Barra a partir do centro: perda para a direita, ganho para a esquerda.
                                        div { class: "relative hidden h-1.5 flex-1 rounded-full bg-muted xl:block",
                                            div {
                                                class: "absolute inset-y-0 rounded-full",
                                                class: if loss > 0.0 { "left-1/2 bg-destructive" } else { "right-1/2 bg-success" },
                                                style: "width:{loss.abs() / worst * 50.0:.1}%",
                                            }
                                        }
                                    }
                                }
                                TableCell { class: "text-muted-foreground", "{cause}" }
                                TableCell { class: "hidden text-right xl:table-cell", span { class: "text-sm font-medium text-primary", "Analisar" } }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn references(all: &[LapMeta], mine: &LapMeta, tab: &str) -> Vec<(String, LapMeta)> {
    let mut all: Vec<&LapMeta> = all.iter().filter(|m| m.same_track(mine) && m.id != mine.id).collect();
    all.sort_by(|a, b| a.time.total_cmp(&b.time));
    let own = |m: &LapMeta| m.kind == LapKind::Own;
    let named = |m: &LapMeta| match m.kind {
        LapKind::Own => format!("{} · volta {}", date(m.session_id), m.lap_number),
        LapKind::Rival => format!("{} (rival)", m.driver),
        LapKind::Imported => m.driver.clone(),
    };
    match tab {
        "pilotos" => {
            all.sort_by_key(|m| m.class != mine.class);
            all.into_iter()
                .filter(|m| !own(m))
                .map(|m| (named(m), m.clone()))
                .collect()
        }
        "suas" => all
            .into_iter()
            .filter(|m| own(m))
            .map(|m| (named(m), m.clone()))
            .collect(),
        _ => {
            let first = |f: &dyn Fn(&LapMeta) -> bool| all.iter().find(|m| m.clean() && f(m)).copied();
            let here = |m: &LapMeta| own(m) && m.session_id == mine.session_id;
            let class = |m: &LapMeta| !own(m) && !m.class.is_empty() && m.class == mine.class;
            let mut out: Vec<(String, LapMeta)> = Vec::new();
            for (name, m) in [
                ("Mais rápida com este carro", first(&|m| m.car == mine.car)),
                ("Melhor rival da sua categoria", first(&class)),
                ("Melhor de outro piloto", first(&|m| !own(m))),
                ("Sua melhor de sempre", first(&|m| own(m) && m.car == mine.car)),
                ("Melhor desta sessão", first(&here)),
                ("Mais rápida nesta pista", first(&|_| true)),
                (
                    "Outra volta desta sessão",
                    all.iter().find(|m| here(m) && !m.pit).copied(),
                ),
            ] {
                if let Some(m) = m.filter(|m| out.iter().all(|o| o.1.id != m.id)) {
                    out.push((name.into(), m.clone()));
                }
            }
            out
        }
    }
}

/// Janela para trocar a volta (`mine`) ou a referência.
#[component]
fn Picker(pair: Pair, mine: bool, on_close: EventHandler<()>) -> Element {
    let mut app = use_app();
    let mut tab = use_signal(|| "sugeridas".to_string());
    let m = pair.mine.clone();
    let list = if mine {
        let laps = app.session_laps(m.session_id);
        laps.into_iter()
            .map(|l| (format!("Volta {}", l.lap_number), l))
            .collect()
    } else {
        references(&app.metas.read(), &m, &tab())
    };
    let current = if mine { m.id } else { pair.reference.id };
    let tabs = [
        ("sugeridas", "Sugeridas"),
        ("pilotos", "Outros pilotos"),
        ("suas", "Suas voltas"),
    ];
    let base = m.time;
    rsx! {
        Dialog { title: if mine { "Suas voltas nesta sessão" } else { "Escolher a referência" }, on_close,
            if !mine {
                Tabs { value: tab(), items: tabs.map(|(a, b)| (a.to_string(), b.to_string())).to_vec(), on_change: move |v| tab.set(v) }
            }
            div { class: "-mx-2 flex max-h-96 flex-col gap-1 overflow-y-auto px-2",
                if list.is_empty() {
                    p { class: "py-8 text-center text-sm text-muted-foreground", "Nenhuma volta aqui ainda. Importe um arquivo .srlap de outro piloto." }
                }
                for (name , l) in list {
                    button {
                        key: "{l.id}",
                        class: "flex items-center gap-4 rounded-lg border border-transparent px-3 py-2.5 text-left transition-colors hover:bg-accent/60",
                        class: if l.id == current { "border-primary/60 bg-accent/40" },
                        onclick: move |_| {
                            if mine {
                                app.analyze(l.id);
                            } else {
                                app.reference.set(Some(l.id));
                            }
                            on_close.call(());
                        },
                        span { class: "min-w-0 flex-1",
                            span { class: "block truncate text-sm font-medium", "{name}" }
                            span { class: "block truncate text-xs text-muted-foreground",
                                if l.kind != LapKind::Own && !name.contains(&l.driver) {
                                    "{l.driver} · "
                                }
                                "{l.car_name()}"
                            }
                        }
                        LapTag { pit: l.pit, valid: l.valid }
                        if !mine {
                            Gap { d: l.time - base, class: "text-sm" }
                        }
                        span { class: "font-semibold tabular-nums", "{fmt_time(l.time)}" }
                    }
                }
            }
            if !mine {
                div { class: "flex gap-2 border-t pt-4",
                    Button {
                        variant: ButtonVariant::Outline,
                        size: ButtonSize::Sm,
                        onclick: move |_| {
                            if let Some(p) = rfd::FileDialog::new().add_filter("Volta", &["srlap"]).pick_files() {
                                app.import_laps(p);
                            }
                        },
                        "Importar volta…"
                    }
                    Button {
                        variant: ButtonVariant::Outline,
                        size: ButtonSize::Sm,
                        title: "Vira a referência padrão deste carro e pista",
                        onclick: move |_| {
                            let r = app.db().set_reference(&m, *app.reference.peek());
                            if app.check(r).is_some() {
                                app.info("Referência padrão atualizada");
                            }
                        },
                        "Usar a atual no overlay e no guia"
                    }
                }
            }
        }
    }
}
