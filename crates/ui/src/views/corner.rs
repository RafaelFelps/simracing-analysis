//! Uma curva da sessão, ou a volta inteira: traçado, dicas e gráficos no mesmo cursor.

use super::session::Header;
use super::*;
use crate::charts::Charts;
use crate::maps::{CircuitMap, LineMap};
use crate::scene::Scene;
use icons::{ChevronLeft, ChevronRight, Minus, Pause, Play, Plus};
use sra_core::analysis::{Grid, TimeKiller};
use std::time::{Duration, Instant};

#[component]
pub fn View(index: Option<usize>) -> Element {
    let mut app = use_app();
    let Some(p) = (app.pair)() else {
        return rsx! {
            Empty { title: "Escolha uma sessão primeiro", hint: "A análise de curva parte de uma sessão." }
        };
    };
    // Outra referência pode ter outras curvas.
    let n = p.cmp.corners.len();
    let index = index.filter(|_| n > 0).map(|i| i.min(n - 1));
    let name = index.map_or("Volta inteira".into(), |i| format!("Curva {}", i + 1));
    let go = move |by: usize| {
        let next = index.map_or(if by == 1 { 0 } else { n - 1 }, |i| (i + by) % n);
        app.route.set(Route::Corner(Some(next)));
    };
    let mut prev = go;
    let mut next = go;
    let loss = index.map_or(p.mine.time - p.reference.time, |i| p.losses[i]);
    let crumbs = vec![
        ("Sessões".to_string(), Route::Sessions),
        ("Sessão".to_string(), Route::Session),
    ];
    rsx! {
        div { class: "flex flex-col gap-5",
            Header { pair: p.clone(), crumbs, here: name.clone() }
            // Outra curva ou outro par de voltas recomeça do início do trecho.
            for p in [p.clone()] {
                Analysis { key: "{p.mine.id}-{p.reference.id}-{index:?}", pair: p.clone(), index,
                    Card { class: "gap-3 py-5",
                        CardContent { class: "flex flex-col gap-3 px-5",
                            div { class: "flex items-center justify-between",
                                Button { variant: ButtonVariant::Outline, size: ButtonSize::IconSm, aria_label: "Curva anterior", disabled: n == 0, onclick: move |_| prev(n - 1), ChevronLeft { class: "size-4" } }
                                div { class: "text-center",
                                    p { class: "font-semibold", "{name}" }
                                    Gap { d: loss, class: "text-sm font-medium" }
                                }
                                Button { variant: ButtonVariant::Outline, size: ButtonSize::IconSm, aria_label: "Próxima curva", disabled: n == 0, onclick: move |_| next(1), ChevronRight { class: "size-4" } }
                            }
                            CircuitMap { track: p.track.clone(), selected: index, h: 250.0, on_pick: move |i| app.route.set(Route::Corner(Some(i))) }
                        }
                    }
                }
            }
        }
    }
}

/// `children` é o mapa da pista, que não depende do cursor.
#[component]
fn Analysis(pair: Pair, index: Option<usize>, children: Element) -> Element {
    let c = &pair.cmp;
    let ds = c.reference.ds;
    let seg = index.map(|i| c.corners[i].seg);
    let span = seg.map_or((0.0, c.reference.len), |s| (s.0 as f32 * ds, s.1 as f32 * ds));
    let cursor = use_signal(|| span.0);
    let killer = index.and_then(|i| c.killers.iter().find(|k| k.corner == i)).cloned();
    let focus = killer.as_ref().filter(|k| k.loss > 0.02).zip(index).map(|(k, i)| {
        let (a, b) = c.corners[i].phases()[k.worst_phase() as usize];
        (a as f32 * ds, b as f32 * ds)
    });
    rsx! {
        div { class: "grid grid-cols-[minmax(21rem,2fr)_5fr] items-start gap-5",
            div { class: "flex flex-col gap-5",
                {children}
                match (index, killer) {
                    (Some(i), Some(k)) => rsx! { Tips { pair: pair.clone(), index: i, loss: k.loss } },
                    _ => rsx! { Worst { pair: pair.clone() } },
                }
            }
            div { class: "flex min-w-0 flex-col gap-5",
                Replay { pair: pair.clone(), span, cursor, whole: index.is_none() }
                Card {
                    CardHeader {
                        CardTitle { "Telemetria" }
                        CardDescription { class: "pr-40",
                            if focus.is_some() {
                                "Passe o mouse para mover os carros e arraste para ampliar. A faixa vermelha é onde se perde mais."
                            } else {
                                "Passe o mouse para mover os carros e arraste para ampliar."
                            }
                        }
                    }
                    CardContent { Charts { pair: pair.clone(), span, focus, cursor } }
                }
            }
        }
    }
}

/// Os dois carros no traçado, com os números do instante. A reprodução anda no tempo da sua volta.
#[component]
fn Replay(pair: Pair, span: (f32, f32), cursor: Signal<f32>, whole: bool) -> Element {
    let mut cursor = cursor;
    let mut playing = use_signal(|| false);
    let mut speed = use_signal(|| "1".to_string());
    let p = pair.clone();
    let mut look = use_app().look;
    // Por tempo, os dois entram juntos no trecho e daí em diante cada um anda no seu.
    let ghost = use_memo(move || {
        if look.read().together {
            return cursor();
        }
        let (m, r) = (&p.cmp.mine, &p.cmp.reference);
        r.dist_at(r.time_at(span.0) + m.time_at(cursor()) - m.time_at(span.0))
    });
    let p = pair.clone();
    use_future(move || {
        let p = p.clone();
        async move {
            let mut last = Instant::now();
            loop {
                tokio::time::sleep(Duration::from_millis(30)).await;
                // O relógio do Windows não acorda no milissegundo pedido: anda o tempo que passou.
                let dt = last.elapsed().as_secs_f32().min(0.2);
                last = Instant::now();
                if !*playing.peek() {
                    continue;
                }
                let m = &p.cmp.mine;
                let k: f32 = speed.peek().parse().unwrap_or(1.0);
                let t = m.time_at(*cursor.peek()) + dt * k;
                if t >= m.time_at(span.1) {
                    playing.set(false);
                }
                cursor.set(m.dist_at(t).clamp(span.0, span.1));
            }
        }
    });
    // Na volta inteira o mapa acompanha o carro, em janelas de 400 m.
    let near = use_memo(move || {
        if !whole {
            return span;
        }
        let step = 200.0;
        let mid = (cursor() / step).round() * step;
        ((mid - step).max(span.0), (mid + step).min(span.1))
    });
    let start = move |_| {
        if !playing() && *cursor.peek() >= span.1 - 1.0 {
            cursor.set(span.0);
        }
        playing.toggle();
    };
    let speeds = ["0.25", "0.5", "1"].map(|s| (s.to_string(), format!("{s}x"))).to_vec();
    let cameras = [
        ("tras", "Perseguição"),
        ("cima", "De cima"),
        ("onboard", "Onboard"),
        ("traçado", "Traçado"),
    ];
    let syncs = [("ponto", "Mesmo ponto"), ("instante", "Mesmo instante")];
    let own = |v: &[(&str, &str)]| {
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect::<Vec<_>>()
    };
    let l = look();
    let flat = l.camera == "traçado";
    let (near_zoom, far_zoom) = ((l.zoom * 1.25).min(4.0), (l.zoom * 0.8).max(0.4));
    let has_pos = pair.cmp.mine.has_pos() && pair.cmp.reference.has_pos();
    let rate = if playing() { speed().parse().unwrap_or(1.0) } else { 0.0 };
    rsx! {
        Card {
            CardContent { class: "@container flex flex-col gap-4",
                div { class: "flex flex-wrap items-center gap-3",
                    Tabs { value: l.camera.clone(), items: own(&cameras), on_change: move |v| look.write().camera = v }
                    div { class: "w-40", title: "No mesmo ponto compara a linha; no mesmo instante mostra quem abre vantagem",
                        Select { value: if l.together { "ponto".to_string() } else { "instante".to_string() }, options: own(&syncs), on_change: move |v| look.write().together = v == "ponto" }
                    }
                    if !l.together {
                        Ahead { cursor, ghost }
                    }
                    if !flat {
                        label { class: "flex items-center gap-2 text-sm", title: "Verde acelera, vermelho freia, cinza alivia",
                            Switch { checked: l.pedals, label: "Pedais na linha", on_change: move |v| look.write().pedals = v }
                            "Pedais na linha"
                        }
                        div { class: "ml-auto flex gap-1",
                            Button { variant: ButtonVariant::Outline, size: ButtonSize::IconSm, aria_label: "Afastar", onclick: move |_| look.write().zoom = far_zoom, Minus { class: "size-4" } }
                            Button { variant: ButtonVariant::Outline, size: ButtonSize::IconSm, aria_label: "Aproximar", onclick: move |_| look.write().zoom = near_zoom, Plus { class: "size-4" } }
                        }
                    }
                }
                div { class: "grid gap-5 @xl:grid-cols-[minmax(0,1fr)_15rem]",
                    if flat {
                        LineMap { pair: pair.clone(), span: near(), cursor, ghost, h: 360.0 }
                    } else if has_pos {
                        div { class: "h-[360px] overflow-hidden rounded-lg bg-muted/50",
                            Scene { pair: pair.clone(), span, cursor, rate, look: l.clone() }
                        }
                    } else {
                        div { class: "flex h-[360px] items-center justify-center rounded-lg bg-muted/50 px-6 text-center text-sm text-muted-foreground",
                            "O 3D precisa da posição do carro, que este jogo não informou."
                        }
                    }
                    div { class: "grid grid-cols-2 gap-3 @xl:flex @xl:flex-col",
                        Dash { pair: pair.clone(), name: "Você", mine: true, at: cursor }
                        Dash { pair: pair.clone(), name: "Referência", mine: false, at: ghost }
                    }
                }
                div { class: "flex items-center gap-4",
                    Button { size: ButtonSize::Icon, aria_label: if playing() { "Pausar" } else { "Reproduzir" }, onclick: start,
                        if playing() {
                            Pause { class: "size-4 fill-current" }
                        } else {
                            Play { class: "size-4 fill-current" }
                        }
                    }
                    Seek { cursor, span }
                    Tabs { value: speed(), items: speeds, on_change: move |v| speed.set(v) }
                }
            }
        }
    }
}

#[component]
fn Seek(cursor: Signal<f32>, span: (f32, f32)) -> Element {
    let mut cursor = cursor;
    rsx! {
        Slider { value: cursor() as f64, min: span.0 as f64, max: span.1 as f64, step: 1.0, on_change: move |v: f64| cursor.set(v as f32) }
    }
}

/// Quanto a referência está à frente no mesmo instante.
#[component]
fn Ahead(cursor: ReadSignal<f32>, ghost: ReadSignal<f32>) -> Element {
    let m = ghost() - cursor();
    let side = if m >= 0.0 { "à frente" } else { "atrás" };
    rsx! { span { class: "text-sm tabular-nums text-muted-foreground", "Referência {m.abs():.0} m {side}" } }
}

/// Velocidade, marcha e pedais de um carro no ponto `at`.
#[component]
fn Dash(pair: Pair, name: &'static str, mine: bool, at: ReadSignal<f32>) -> Element {
    let g: &Grid = if mine { &pair.cmp.mine } else { &pair.cmp.reference };
    let i = g.idx(at());
    let dot = if mine { "bg-mine" } else { "bg-reference" };
    let pedals = g.has_pedals();
    rsx! {
        div { class: "flex flex-1 flex-col justify-between gap-2 rounded-lg bg-muted/50 px-4 py-3",
            div { class: "flex items-center gap-2 text-sm",
                span { class: "size-2.5 rounded-full {dot}" }
                "{name}"
            }
            div { class: "flex items-baseline justify-between tabular-nums",
                span { span { class: "text-2xl font-semibold", "{g.speed[i]:.0}" } span { class: "ml-1 text-xs text-muted-foreground", "km/h" } }
                if pedals {
                    span { class: "text-2xl font-semibold", "{super::live::gear(g.gear[i] as i32)}" }
                }
            }
            if pedals {
                Meter { value: g.throttle[i], color: "bg-success", label: "Acelerador" }
                Meter { value: g.brake[i], color: "bg-destructive", label: "Freio" }
            } else {
                p { class: "text-xs text-muted-foreground", "Pedais não publicados pelo jogo" }
            }
        }
    }
}

#[component]
pub fn Meter(value: f32, color: &'static str, label: &'static str) -> Element {
    rsx! {
        div { class: "h-2 overflow-hidden rounded-full bg-background", title: "{label}",
            div { class: "h-full rounded-full {color}", style: "width:{value.clamp(0.0, 1.0) * 100.0:.0}%" }
        }
    }
}

#[component]
fn Tips(pair: Pair, index: usize, loss: f32) -> Element {
    let mut tab = use_signal(|| "dicas".to_string());
    let tabs = [("dicas", "Dicas"), ("voltas", "Nesta sessão")].map(|(a, b)| (a.to_string(), b.to_string()));
    let Some(k) = pair.cmp.killers.iter().find(|k| k.corner == index) else {
        return rsx! {};
    };
    rsx! {
        Card { class: "py-5",
            CardContent { class: "flex flex-col gap-4 px-5",
                Tabs { class: "w-full", value: tab(), items: tabs.to_vec(), on_change: move |v| tab.set(v) }
                if tab() == "dicas" {
                    if loss > 0.02 {
                        div { class: "flex flex-col gap-1.5",
                            p { class: "font-medium", {k.causes.first().cloned().unwrap_or("Diferença espalhada".into())} }
                            for c in k.causes.iter().skip(1).take(3) {
                                p { class: "text-sm text-muted-foreground", "{c}" }
                            }
                            p { class: "text-sm text-muted-foreground", "A maior parte se perde {k.worst_phase().label()}." }
                        }
                    }
                    p { class: "border-l-2 border-primary pl-3 text-sm leading-relaxed", "{k.tip}" }
                    Numbers { rows: numbers(k, pair.cmp.reference.has_pedals()) }
                } else {
                    History { pair: pair.clone(), index }
                }
            }
        }
    }
}

fn numbers(k: &TimeKiller, pedals: bool) -> Vec<(&'static str, String, String)> {
    let (a, b) = (&k.mine, &k.reference);
    let opt = |x: Option<f32>| x.map_or("sem".to_string(), |v| format!("{v:.0} m"));
    let speed = |v: f32| format!("{v:.0} km/h");
    let pct = |v: f32| format!("{:.0}%", v * 100.0);
    let mut rows = vec![
        ("Velocidade no ápice", speed(a.min_speed), speed(b.min_speed)),
        ("Velocidade na saída", speed(a.exit_speed), speed(b.exit_speed)),
    ];
    if pedals {
        rows.insert(0, ("Freada", opt(a.brake_at), opt(b.brake_at)));
        rows.insert(1, ("Pico de freio", pct(a.peak_brake), pct(b.peak_brake)));
        rows.push(("Volta a acelerar", opt(a.throttle_at), opt(b.throttle_at)));
        rows.push(("Marcha", a.gear.to_string(), b.gear.to_string()));
    }
    rows
}

#[component]
fn Numbers(rows: Vec<(&'static str, String, String)>) -> Element {
    rsx! {
        Table {
            TableHeader { class: "bg-transparent",
                TableRow { class: "hover:bg-transparent",
                    TableHead { class: "pl-0" }
                    TableHead { class: "text-right", "Você" }
                    TableHead { class: "pr-0 text-right", "Referência" }
                }
            }
            TableBody {
                for (name , a , b) in rows {
                    TableRow { key: "{name}",
                        TableCell { class: "py-2 pl-0 text-muted-foreground", "{name}" }
                        TableCell { class: "whitespace-nowrap py-2 text-right tabular-nums", "{a}" }
                        TableCell { class: "whitespace-nowrap py-2 pr-0 text-right tabular-nums", "{b}" }
                    }
                }
            }
        }
    }
}

/// O tempo desta curva em cada volta da sessão.
#[component]
fn History(pair: Pair, index: usize) -> Element {
    let app = use_app();
    let p = pair.clone();
    let rows = use_hook(|| {
        let r = &p.cmp.reference;
        let seg = p.cmp.corners[index].seg;
        let (a, b) = (r.dist(seg.0), r.dist(seg.1));
        let db = app.db();
        let time = |m: LapMeta| {
            let g = Grid::new(&db.lap(m.id).ok()?);
            Some((m, g.time_at(b) - g.time_at(a)))
        };
        app.session_laps(p.mine.session_id)
            .into_iter()
            .filter_map(time)
            .collect::<Vec<_>>()
    });
    let seg = pair.cmp.corners[index].seg;
    let refer = pair.cmp.reference.t[seg.1] - pair.cmp.reference.t[seg.0];
    let best = rows
        .iter()
        .filter(|r| r.0.clean())
        .map(|r| r.1)
        .fold(f32::INFINITY, f32::min);
    rsx! {
        Table {
            TableHeader { class: "bg-transparent",
                TableRow { class: "hover:bg-transparent",
                    TableHead { class: "pl-0", "Volta" }
                    TableHead { "Na curva" }
                    TableHead { "Dif." }
                    TableHead {}
                }
            }
            TableBody {
                for (m , t) in rows {
                    TableRow { key: "{m.id}", data_state: if m.id == pair.mine.id { "selected" } else { "" },
                        TableCell { class: "py-2 pl-2 font-medium", "{m.lap_number}" }
                        TableCell { class: "py-2 tabular-nums", "{t:.3}" }
                        TableCell { class: "py-2", Gap { d: t - refer } }
                        TableCell { class: "py-2 text-right",
                            if m.clean() && t == best {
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

/// As curvas que mais custam tempo na volta.
#[component]
fn Worst(pair: Pair) -> Element {
    let mut app = use_app();
    let bad: Vec<_> = pair
        .cmp
        .killers
        .iter()
        .filter(|k| k.loss > 0.02)
        .take(8)
        .cloned()
        .collect();
    rsx! {
        Card { class: "py-5",
            CardHeader { class: "px-5", CardTitle { "Onde se perde mais" } }
            CardContent { class: "flex flex-col gap-1 px-3",
                if bad.is_empty() {
                    p { class: "px-2 text-sm text-muted-foreground", "Você não perde tempo relevante em nenhuma curva." }
                }
                for k in bad {
                    button {
                        key: "{k.corner}",
                        class: "flex items-center gap-3 rounded-md px-2 py-2 text-left text-sm transition-colors hover:bg-accent/60",
                        onclick: move |_| app.route.set(Route::Corner(Some(k.corner))),
                        span { class: "w-16 shrink-0 font-medium", "Curva {k.corner + 1}" }
                        Gap { d: k.loss }
                        span { class: "truncate text-muted-foreground", {k.causes.first().cloned().unwrap_or_default()} }
                    }
                }
            }
        }
    }
}
