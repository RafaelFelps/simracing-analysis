use crate::hotkey::{self, Hotkey};
use crate::overlay::OverlayCfg;
use crate::theme::*;
use crate::views::{self, guide::GuideView, pov::Pov, sessions::ListView, setups::SetupsView};
use anyhow::Result;
use eframe::egui::{self, *};
use sra_core::analysis::{Comparison, Grid as LapGrid, Summary, compare, summarize};
use sra_core::coaching::Flow;
use sra_core::live::LiveRef;
use sra_core::model::*;
use sra_core::service::{self, Event, Shared};
use sra_core::settings::Settings;
use sra_core::setups::Roots;
use sra_core::storage::Db;
use sra_core::turn::Turn;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, atomic::Ordering::Relaxed, mpsc};
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Live,
    Sessions,
    Coaching,
    Guide,
    Setups,
    Config,
}

/// Onde você está dentro de Sessões. Toda análise parte de uma sessão escolhida.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    List,
    Session,
    /// Uma curva, ou a volta inteira.
    Corner(Option<usize>),
}

/// Janela aberta para trocar uma das voltas; a referência tem abas.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Mine,
    Reference(usize),
}

const MENU: [(View, &str); 6] = [
    (View::Live, "Ao vivo"),
    (View::Sessions, "Sessões"),
    (View::Coaching, "Coaching"),
    (View::Guide, "Guia de pista"),
    (View::Setups, "Setups"),
    (View::Config, "Configurações"),
];

/// Par de voltas carregado, compartilhado pelas páginas da sessão e da curva.
pub struct Pair {
    pub mine: LapMeta,
    pub reference: LapMeta,
    pub cmp: Comparison,
    pub window: crate::charts::Span,
}

/// Tempo em cada curva, por volta.
pub type CornerTimes = Vec<(i64, Vec<f32>)>;
/// Sessão, quantidade de voltas e referência para as quais os tempos valem.
type TimesKey = (i64, usize, i64);

/// Exclusões que pedem confirmação.
pub enum Confirm {
    Lap(i64),
    Session(i64),
    Demo,
    Flow(usize),
    Setup(i64),
}

pub struct App {
    pub db: Db,
    pub shared: Arc<Shared>,
    rx: mpsc::Receiver<Event>,
    pub view: View,
    pub metas: Vec<LapMeta>,
    pub page: Page,
    pub list: ListView,
    pub pick: Option<Pick>,
    /// Aba da página da curva: 0 = desempenho da sessão, 1 = dicas.
    pub corner_tab: usize,
    pub show_3d: bool,
    corner_times: Option<(TimesKey, CornerTimes)>,
    pub session: Option<i64>,
    pub summary: Option<(i64, usize, Option<Summary>)>,
    pub mine_id: Option<i64>,
    pub ref_id: Option<i64>,
    pub pair: Option<Pair>,
    pub guide: Option<LiveRef>,
    pub guides: GuideView,
    pub guide_window: crate::charts::Span,
    pub flows: Vec<Flow>,
    pub pov: Pov,
    pub setups: SetupsView,
    pub settings: Settings,
    pub roots: Roots,
    overlay: Option<Child>,
    want_key: Arc<Mutex<Hotkey>>,
    keys: mpsc::Receiver<()>,
    key_turn: Turn,
    next_key: Instant,
    /// Data do executável ao abrir, para notar uma atualização com o app aberto.
    built: Option<SystemTime>,
    pub confirm: Option<(String, Confirm)>,
    toasts: Vec<(String, bool, Instant)>,
    next_scan: Instant,
    shots: Option<Shots>,
}

struct Shots {
    dir: PathBuf,
    step: usize,
    frames: u32,
}

impl App {
    pub fn new(ctx: &Context, shots: Option<PathBuf>) -> Result<App> {
        let db = Db::open_default()?;
        let settings = Settings::load(&db);
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        shared.demo.store(shots.is_some(), Relaxed);
        service::spawn(shared.clone(), Some(tx));
        let want_key = Arc::new(Mutex::new(OverlayCfg::load(&db).hotkey));
        let (key_tx, keys) = mpsc::channel();
        if shots.is_none() {
            let ctx = ctx.clone();
            hotkey::listen(want_key.clone(), key_tx, move || ctx.request_repaint());
        }
        let mut app = App {
            metas: db.metas()?,
            flows: db.flows()?,
            db,
            shared,
            rx,
            view: View::Live,
            page: Page::List,
            list: ListView::default(),
            pick: None,
            corner_tab: 1,
            show_3d: true,
            corner_times: None,
            session: None,
            summary: None,
            mine_id: None,
            ref_id: None,
            pair: None,
            guide: None,
            guides: GuideView::default(),
            guide_window: crate::charts::Span::full(1.0),
            pov: Pov::default(),
            setups: SetupsView::default(),
            roots: Roots::new(),
            settings,
            overlay: None,
            want_key,
            keys,
            key_turn: Turn::new(&sra_core::data_dir(), "atalho.lock"),
            next_key: Instant::now(),
            built: exe_date(),
            confirm: None,
            toasts: Vec::new(),
            next_scan: Instant::now(),
            shots: shots.map(|dir| Shots {
                dir,
                step: 0,
                frames: 0,
            }),
        };
        app.lock_overlay();
        app.refresh_roots();
        app.setups.list = app.db.setups()?;
        if app.shots.is_some() {
            // Com voltas próprias no banco, as imagens mostram a mais recente delas.
            let own = app
                .metas
                .iter()
                .filter(|m| m.sim != Sim::Demo && m.kind == LapKind::Own);
            match own.map(|m| m.session_id).max() {
                Some(session) => app.open_session(session),
                None => {
                    app.load_demo();
                    if let Some(s) = app.session {
                        app.open_session(s);
                    }
                }
            }
            app.start_flow();
        }
        Ok(app)
    }

    pub fn refresh_roots(&mut self) {
        self.roots = self.settings.all_roots();
    }

    pub fn save_settings(&mut self) {
        let r = self.settings.save(&self.db);
        self.check(r);
    }

    /// O overlay também grava esta configuração, então ela é sempre lida do banco.
    pub fn save_overlay_cfg(&mut self, c: &OverlayCfg) {
        let r = self.db.put("overlay", c);
        self.check(r);
        if c.moving && !self.overlay_on() {
            self.toggle_overlay();
        }
    }

    fn hotkey(&self) -> Hotkey {
        self.want_key.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Atende o atalho e acompanha a troca dele, que também pode ser feita no overlay.
    fn hotkeys(&mut self) {
        if self.next_key < Instant::now() {
            self.next_key = Instant::now() + Duration::from_secs(1);
            let new = OverlayCfg::load(&self.db).hotkey;
            *self.want_key.lock().unwrap_or_else(|e| e.into_inner()) = new;
        }
        while self.keys.try_recv().is_ok() {
            let other = Turn::taken(&sra_core::data_dir(), sra_core::overlay::LOCK);
            if self.overlay_on() {
                let mut c = OverlayCfg::load(&self.db);
                c.hidden = !c.hidden;
                self.save_overlay_cfg(&c);
            } else if !other && self.key_turn.mine() {
                // Com o overlay de outro app ligado, quem atende é ele.
                self.toggle_overlay();
            }
        }
    }

    fn lock_overlay(&mut self) {
        let mut c = OverlayCfg::load(&self.db);
        if c.moving {
            c.moving = false;
            self.save_overlay_cfg(&c);
        }
    }

    pub fn info(&mut self, s: impl Into<String>) {
        self.toasts.push((s.into(), false, Instant::now()));
    }

    pub fn error(&mut self, s: impl Into<String>) {
        self.toasts.push((s.into(), true, Instant::now()));
    }

    /// Mostra o erro ao usuário e segue.
    pub fn check<T>(&mut self, r: Result<T>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(e) => {
                self.error(format!("{e:#}"));
                None
            }
        }
    }

    pub fn reload_laps(&mut self) {
        let r = self.db.metas();
        if let Some(m) = self.check(r) {
            self.metas = m;
        }
        let has = |id: Option<i64>| id.filter(|i| self.metas.iter().any(|m| m.id == *i));
        (self.mine_id, self.ref_id) = (has(self.mine_id), has(self.ref_id));
        if self.mine_id.is_none() || self.ref_id.is_none() {
            self.pair = None;
        }
        // A volta aberta foi excluída: mostra outra da mesma sessão, ou volta para a lista.
        if self.mine_id.is_none()
            && self.page != Page::List
            && let Some(s) = self.session
        {
            self.open_session(s);
        }
        self.summary = None;
        self.guide = None;
    }

    /// Voltas do piloto na sessão, em ordem.
    pub fn session_laps(&self, session: i64) -> Vec<LapMeta> {
        let own = |m: &&LapMeta| m.session_id == session && m.kind == LapKind::Own;
        self.metas.iter().filter(own).cloned().collect()
    }

    /// Abre a sessão na melhor volta limpa dela.
    pub fn open_session(&mut self, session: i64) {
        let laps = self.session_laps(session);
        let best = laps.iter().min_by(|a, b| {
            let key = |m: &LapMeta| (!m.clean(), m.pit);
            key(a).cmp(&key(b)).then(a.time.total_cmp(&b.time))
        });
        let Some(id) = best.map(|m| m.id) else {
            (self.page, self.session) = (Page::List, None);
            return;
        };
        self.ref_id = None;
        self.page = Page::Session;
        self.analyze(id);
    }

    /// Tempo de cada volta da sessão em cada curva da comparação aberta.
    pub fn corner_times(&mut self) -> CornerTimes {
        let (Some(session), Some(p)) = (self.session, &self.pair) else {
            return Vec::new();
        };
        let laps = self.session_laps(session);
        let key = (session, laps.len(), p.reference.id);
        if self.corner_times.as_ref().is_none_or(|t| t.0 != key) {
            let ds = p.cmp.reference.ds;
            let times = laps.iter().filter_map(|m| {
                let g = LapGrid::new(&self.db.lap(m.id).ok()?);
                let at = |i: usize| g.time_at(i as f32 * ds);
                let per = p.cmp.corners.iter().map(|c| at(c.seg.1) - at(c.seg.0));
                Some((m.id, per.collect()))
            });
            self.corner_times = Some((key, times.collect()));
        }
        self.corner_times.as_ref().map(|t| t.1.clone()).unwrap_or_default()
    }

    pub fn meta(&self, id: i64) -> Option<&LapMeta> {
        self.metas.iter().find(|m| m.id == id)
    }

    pub fn load_demo(&mut self) {
        let r = self.db.delete_sim(Sim::Demo);
        self.check(r);
        for mut lap in sra_core::demo::session() {
            let r = self.db.save_lap(&mut lap);
            self.check(r);
        }
        self.reload_laps();
        let demo: Vec<&LapMeta> = self.metas.iter().filter(|m| m.sim == Sim::Demo).collect();
        let own = demo
            .iter()
            .find(|m| m.kind == LapKind::Own)
            .map(|m| (m.id, m.session_id));
        self.ref_id = demo.iter().find(|m| m.kind == LapKind::Imported).map(|m| m.id);
        self.mine_id = own.map(|o| o.0);
        self.session = own.map(|o| o.1);
    }

    /// Escolhe a volta a analisar e, se preciso, uma referência compatível.
    pub fn analyze(&mut self, id: i64) {
        self.mine_id = Some(id);
        let Some(m) = self.meta(id).cloned() else { return };
        self.session = Some(m.session_id);
        let fits = self
            .ref_id
            .and_then(|r| self.meta(r))
            .is_some_and(|r| r.same_track(&m) && r.id != id);
        if !fits {
            let r = self.db.reference_for(&m);
            let chosen = self.check(r).flatten().map(|l| l.meta.id).filter(|r| *r != id);
            self.ref_id = chosen.or_else(|| {
                // De preferência uma volta limpa e da mesma categoria; na falta, qualquer uma que não seja de boxes.
                self.metas
                    .iter()
                    .filter(|o| o.id != id && o.same_track(&m) && !o.pit)
                    .min_by(|a, b| {
                        let rank = |o: &LapMeta| (!o.valid, o.class != m.class);
                        rank(a).cmp(&rank(b)).then(a.time.total_cmp(&b.time))
                    })
                    .map(|o| o.id)
            });
            // Sem outra volta na pista, a tela abre comparando a volta com ela mesma.
            self.ref_id.get_or_insert(id);
        }
        self.view = View::Sessions;
        if self.page == Page::List {
            self.page = Page::Session;
        }
    }

    /// Mantém `pair` de acordo com as voltas escolhidas.
    pub fn sync_pair(&mut self) -> bool {
        let (Some(a), Some(b)) = (self.mine_id, self.ref_id) else {
            self.pair = None;
            return false;
        };
        if self
            .pair
            .as_ref()
            .is_some_and(|p| p.mine.id == a && p.reference.id == b)
        {
            return true;
        }
        let loaded = self.db.lap(a).and_then(|m| Ok((m, self.db.lap(b)?)));
        let Some((m, r)) = self.check(loaded) else {
            (self.mine_id, self.ref_id, self.pair) = (None, None, None);
            return false;
        };
        let cmp = compare(&m, &r);
        self.pov.start(0.0);
        self.pair = Some(Pair {
            window: crate::charts::Span::full(cmp.reference.len),
            mine: m.meta,
            reference: r.meta,
            cmp,
        });
        true
    }

    pub fn session_summary(&mut self, session: i64) -> Option<&Summary> {
        let count = self.metas.iter().filter(|m| m.session_id == session).count();
        if self.summary.as_ref().is_none_or(|s| (s.0, s.1) != (session, count)) {
            let ids: Vec<i64> = self
                .metas
                .iter()
                .filter(|m| m.session_id == session && m.kind == LapKind::Own)
                .map(|m| m.id)
                .collect();
            let laps: Vec<Lap> = ids.iter().filter_map(|id| self.db.lap(*id).ok()).collect();
            self.summary = Some((session, count, summarize(&laps)));
        }
        self.summary.as_ref()?.2.as_ref()
    }

    pub fn start_flow(&mut self) {
        let (Some(a), Some(b)) = (self.mine_id, self.ref_id) else {
            return;
        };
        let laps = self.db.lap(a).and_then(|m| Ok((m, self.db.lap(b)?)));
        let Some((m, r)) = self.check(laps) else { return };
        match Flow::new(&m, &r) {
            Some(f) => {
                // Relê do banco: a thread de gravação também atualiza os treinos.
                let r = self.db.flows();
                let Some(mut flows) = self.check(r) else { return };
                flows.retain(|o| (o.sim, &o.track, &o.layout, &o.car) != (f.sim, &f.track, &f.layout, &f.car));
                flows.insert(0, f);
                self.flows = flows;
                let r = self.db.save_flows(&self.flows);
                self.check(r);
                self.view = View::Coaching;
            }
            None => self.info("Você já está no ritmo dessa referência. Escolha uma mais rápida."),
        }
    }

    pub fn import_laps(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            let r = std::fs::read(&p)
                .map_err(Into::into)
                .and_then(|b| sra_core::lapfile::decode(&b))
                .and_then(|mut l| {
                    l.meta.kind = LapKind::Imported;
                    self.db.save_lap(&mut l)?;
                    Ok(l.meta)
                });
            if let Some(m) = self.check(r) {
                self.info(format!(
                    "Volta importada: {} em {} ({})",
                    fmt_time(m.time),
                    m.track_name(),
                    m.driver
                ));
            }
        }
        self.reload_laps();
    }

    pub fn export_lap(&mut self, id: i64) {
        let Some(m) = self.meta(id) else { return };
        let name: String = format!("{}_{}_{}", m.track, m.car, fmt_time(m.time))
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' })
            .collect();
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Volta", &["srlap"])
            .set_file_name(format!("{name}.srlap"))
            .save_file()
        else {
            return;
        };
        let r = self
            .db
            .lap(id)
            .and_then(|l| sra_core::lapfile::encode(&l))
            .and_then(|b| std::fs::write(&path, b).map_err(Into::into));
        if self.check(r).is_some() {
            self.info(format!("Volta salva em {}", path.display()));
        }
    }

    pub fn overlay_on(&mut self) -> bool {
        self.overlay.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    pub fn toggle_overlay(&mut self) {
        if self.overlay_on() {
            self.stop_overlay();
            return;
        }
        if Turn::taken(&sra_core::data_dir(), sra_core::overlay::LOCK) {
            return self.error("O overlay já foi ligado por outro app aberto.");
        }
        // O overlay sairia de outra versão do app, e as configurações não bateriam.
        if self.built != exe_date() {
            return self.error("O app foi atualizado. Feche e abra de novo para usar o overlay.");
        }
        let mut c = OverlayCfg::load(&self.db);
        if c.hidden {
            c.hidden = false;
            let r = self.db.put("overlay", &c);
            self.check(r);
        }
        let demo = self.shared.demo.load(Relaxed);
        let r = std::env::current_exe().and_then(|exe| {
            let mut c = Command::new(exe);
            c.arg("--overlay");
            if demo {
                c.arg("--demo");
            }
            // O overlay encerra quando este pipe fecha, inclusive se o app travar.
            c.stdin(Stdio::piped()).spawn()
        });
        self.overlay = self.check(r.map_err(Into::into));
    }

    fn stop_overlay(&mut self) {
        if let Some(mut c) = self.overlay.take() {
            let _ = c.kill();
            let _ = c.wait();
            // Religar o overlay não deve abrir no modo de edição, que cobre a tela.
            self.lock_overlay();
        }
    }

    pub fn set_demo(&mut self, on: bool) {
        self.shared.demo.store(on, Relaxed);
        if self.overlay_on() {
            self.stop_overlay();
            self.toggle_overlay();
        }
    }

    fn run_confirmed(&mut self, c: Confirm) {
        let r = match c {
            Confirm::Lap(id) => self.db.delete_lap(id),
            Confirm::Session(s) => self
                .metas
                .iter()
                .filter(|m| m.session_id == s)
                .try_for_each(|m| self.db.delete_lap(m.id)),
            Confirm::Demo => {
                self.flows.retain(|f| f.sim != Sim::Demo);
                self.db
                    .delete_sim(Sim::Demo)
                    .and_then(|_| self.db.save_flows(&self.flows))
            }
            Confirm::Flow(i) => {
                self.flows.remove(i);
                self.db.save_flows(&self.flows)
            }
            Confirm::Setup(id) => self.setups.delete(&self.db, id),
        };
        self.check(r);
        self.reload_laps();
    }

    fn events(&mut self) {
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Lap(m) => {
                    if m.kind == LapKind::Own {
                        self.info(format!("Volta {} gravada: {}", m.lap_number, fmt_time(m.time)));
                        self.session.get_or_insert(m.session_id);
                    }
                    self.reload_laps();
                    let r = self.db.flows();
                    self.flows = self.check(r).unwrap_or_default();
                }
                Event::StepDone(s) => self.info(s),
                Event::Error(s) => self.error(s),
            }
        }
    }

    fn capture(&mut self, ctx: &Context) {
        let Some(s) = &mut self.shots else { return };
        const STEPS: [(&str, View, Page); 9] = [
            ("ao-vivo", View::Live, Page::List),
            ("sessoes", View::Sessions, Page::List),
            ("sessao", View::Sessions, Page::Session),
            ("curva", View::Sessions, Page::Corner(Some(0))),
            ("volta", View::Sessions, Page::Corner(None)),
            ("coaching", View::Coaching, Page::List),
            ("guia", View::Guide, Page::List),
            ("setups", View::Setups, Page::List),
            ("configuracoes", View::Config, Page::List),
        ];
        let name;
        (name, self.view, self.page) = STEPS[s.step.min(STEPS.len() - 1)];
        s.frames += 1;
        // O painel ao vivo precisa de alguns segundos de volta para ter o que mostrar.
        let wait = if s.step == 0 { 240 } else { 15 };
        if s.frames == wait {
            let path = s.dir.join(format!("{}-{name}.png", s.step + 1));
            ctx.request_screenshot(move |img| {
                let _ = save_png(&path, &img);
            });
        }
        if s.frames > wait + 15 {
            s.step += 1;
            s.frames = 0;
            if s.step == STEPS.len() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        ctx.request_repaint();
    }
}

fn exe_date() -> Option<SystemTime> {
    std::env::current_exe()
        .and_then(std::fs::metadata)
        .and_then(|m| m.modified())
        .ok()
}

pub fn save_png(path: &std::path::Path, img: &ColorImage) -> Result<()> {
    let f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut e = png::Encoder::new(f, img.resolution()[0] as u32, img.resolution()[1] as u32);
    e.set_color(png::ColorType::Rgba);
    let bytes: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
    e.write_header()?.write_image_data(&bytes)?;
    Ok(())
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.events();
        self.hotkeys();
        if self.next_scan < Instant::now() {
            self.next_scan = Instant::now() + Duration::from_secs(5);
            views::setups::watch(self);
        }
        self.capture(ctx);
        let playing = self.view == View::Sessions && self.pov.playing && matches!(self.page, Page::Corner(_));
        let ms = match self.view {
            _ if playing => 8,
            View::Live => 33,
            _ => 500,
        };
        ctx.request_repaint_after(Duration::from_millis(ms));
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let live = self.shared.snapshot();
        Panel::left("menu")
            .exact_size(190.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(SURFACE).inner_margin(12))
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("SimRacing\nAnalysis").size(20.0).strong());
                ui.add_space(14.0);
                for (v, name) in MENU {
                    let b = Button::selectable(self.view == v, RichText::new(name).size(15.0));
                    if ui.add_sized([166.0, 32.0], b).clicked() {
                        // Clicar de novo em Sessões volta para a lista.
                        if self.view == v {
                            self.page = Page::List;
                        }
                        self.view = v;
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    let on = self.overlay_on();
                    if ui
                        .add_sized(
                            [166.0, 30.0],
                            Button::new(if on { "Desligar overlay" } else { "Ligar overlay" }),
                        )
                        .clicked()
                    {
                        self.toggle_overlay();
                    }
                    if ui
                        .add_sized([166.0, 30.0], Button::new("Configurar overlay"))
                        .on_hover_text(format!("{} mostra e oculta o overlay", self.hotkey().label()))
                        .clicked()
                    {
                        let mut c = OverlayCfg::load(&self.db);
                        c.moving = !c.moving;
                        self.save_overlay_cfg(&c);
                    }
                    let (color, text) = match live.sim {
                        Some(s) => (GOOD, s.label()),
                        None => (AXIS, "Nenhum jogo aberto"),
                    };
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 5.0, color);
                        ui.label(dim(text).small());
                    });
                });
            });
        CentralPanel::default()
            .frame(egui::Frame::new().fill(PAGE).inner_margin(18))
            .show(ui, |ui| match self.view {
                View::Live => views::live::show(self, ui, &live),
                View::Sessions => match self.page {
                    Page::List => views::sessions::show(self, ui),
                    Page::Session => views::session::show(self, ui),
                    Page::Corner(c) => views::corner::show(self, ui, c),
                },
                View::Coaching => views::coaching::show(self, ui),
                View::Guide => views::guide::show(self, ui, &live),
                View::Setups => views::setups::show(self, ui, &live),
                View::Config => views::config::show(self, ui),
            });

        let dropped: Vec<PathBuf> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        let (laps, others): (Vec<_>, Vec<_>) = dropped
            .into_iter()
            .partition(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("srlap")));
        if !laps.is_empty() {
            self.import_laps(laps);
        }
        if !others.is_empty() {
            views::setups::import(self, others, None);
            self.view = View::Setups;
        }

        if let Some((text, _)) = &self.confirm {
            let mut answer = None;
            let m = Modal::new(Id::unique("confirmar")).show(ui.ctx(), |ui| {
                ui.set_width(360.0);
                ui.label(text);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(Button::new("Excluir").fill(BAD)).clicked() {
                        answer = Some(true);
                    }
                    if ui.button("Cancelar").clicked() {
                        answer = Some(false);
                    }
                });
            });
            if m.should_close() {
                answer.get_or_insert(false);
            }
            if let Some(yes) = answer {
                let (_, c) = self.confirm.take().unwrap();
                if yes {
                    self.run_confirmed(c);
                }
            }
        }

        self.toasts
            .retain(|t| t.2.elapsed().as_secs() < if t.1 { 12 } else { 5 });
        if !self.toasts.is_empty() {
            Area::new(Id::unique("avisos"))
                .anchor(Align2::RIGHT_BOTTOM, [-18.0, -18.0])
                .show(ui.ctx(), |ui| {
                    for (text, bad, _) in self.toasts.iter().rev().take(4) {
                        egui::Frame::new()
                            .fill(RAISED)
                            .stroke(Stroke::new(1.0, if *bad { BAD } else { AXIS }))
                            .corner_radius(8)
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_max_width(380.0);
                                ui.label(if *bad { format!("Erro: {text}") } else { text.clone() });
                            });
                    }
                });
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.stop_overlay();
        self.shared.stop.store(true, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(app: &mut App, ctx: &Context, events: Vec<egui::Event>) -> Vec<(String, Pos2)> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1360.0, 860.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest()));
        out.textures_delta.clear();
        let texts = out.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Text(t) => Some((t.galley.text().to_string(), t.pos + t.galley.size() / 2.0)),
            _ => None,
        });
        texts.collect()
    }

    fn click(app: &mut App, ctx: &Context, label: &str) {
        frame(app, ctx, vec![]);
        let all = frame(app, ctx, vec![]);
        let at = all.iter().find(|t| t.0 == label).unwrap_or_else(|| panic!("{label}")).1;
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(app, ctx, vec![egui::Event::PointerMoved(at)]);
        frame(app, ctx, vec![button(true)]);
        frame(app, ctx, vec![button(false)]);
    }

    /// As opções clicadas em Configurações chegam ao banco, de onde o overlay as lê.
    #[test]
    fn settings_screen_changes_the_overlay_config() {
        let dir = std::env::temp_dir().join(format!("sra-app-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: é o único teste deste executável que lê ou altera o ambiente.
        unsafe { std::env::set_var("SRA_DATA_DIR", &dir) };
        let ctx = Context::default();
        crate::theme::apply(&ctx);
        let mut app = App::new(&ctx, None).unwrap();
        click(&mut app, &ctx, "Configurações");
        assert!(app.view == View::Config);
        let on = |app: &App| {
            OverlayCfg::load(&app.db)
                .widgets
                .iter()
                .map(|w| w.on)
                .collect::<Vec<_>>()
        };
        click(&mut app, &ctx, "Volante");
        assert_eq!(on(&app), [true, true, true, true, true, false, true, true, true]);
        click(&mut app, &ctx, "Próxima curva");
        assert_eq!(on(&app), [true, false, true, true, true, false, true, true, true]);

        // Trocar o atalho: clica no botão e aperta a combinação.
        click(&mut app, &ctx, "Ctrl+Alt+O");
        let key = egui::Event::Key {
            key: Key::F9,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::ALT,
        };
        frame(&mut app, &ctx, vec![key]);
        assert_eq!(OverlayCfg::load(&app.db).hotkey.label(), "Alt+F9");

        // "Restaurar padrão" mantém o atalho escolhido.
        click(&mut app, &ctx, "Restaurar padrão");
        assert_eq!(on(&app), [true; 9]);
        assert_eq!(OverlayCfg::load(&app.db).hotkey.label(), "Alt+F9");

        // Sessões: escolher a sessão, abrir uma curva, andar entre elas e voltar.
        app.load_demo();
        click(&mut app, &ctx, "Sessões");
        assert!(app.page == Page::List);
        click(&mut app, &ctx, "Autódromo Demo");
        assert!(app.page == Page::Session);
        let mine = app.meta(app.mine_id.unwrap()).unwrap().clone();
        let laps = app.session_laps(mine.session_id);
        assert!(
            laps.iter().all(|m| !m.clean() || m.time >= mine.time),
            "abre na melhor volta"
        );
        assert_ne!(app.mine_id, app.ref_id);
        click(&mut app, &ctx, "Volta 2");
        assert_eq!(app.meta(app.mine_id.unwrap()).unwrap().lap_number, 2);
        click(&mut app, &ctx, "Analisar");
        assert!(app.page == Page::Corner(Some(0)));
        click(&mut app, &ctx, "Próxima ›");
        assert!(app.page == Page::Corner(Some(1)));
        // Os carros andam ao reproduzir e, em pausa, seguem o mouse sobre os gráficos.
        let start = app.pov.t;
        click(&mut app, &ctx, "Reproduzir");
        (0..10).for_each(|_| drop(frame(&mut app, &ctx, vec![])));
        assert!(app.pov.playing && app.pov.t > start);
        click(&mut app, &ctx, "Pausar");
        let paused = app.pov.t;
        let screen = ctx.content_rect();
        let over = pos2(screen.right() - 120.0, screen.bottom() - 90.0);
        (0..3).for_each(|_| drop(frame(&mut app, &ctx, vec![egui::Event::PointerMoved(over)])));
        assert!(!app.pov.playing && app.pov.t > paused);
        let times = app.corner_times();
        assert_eq!(times.len(), laps.len());
        click(&mut app, &ctx, "Sessão");
        assert!(app.page == Page::Session);
        app.run_confirmed(Confirm::Session(mine.session_id));
        frame(&mut app, &ctx, vec![]);
        assert!(app.page == Page::List);
        // Guia de pista: estudar uma pista sem nenhuma volta nela.
        click(&mut app, &ctx, "Guia de pista");
        click(&mut app, &ctx, "Interlagos");
        assert_eq!(app.guides.open, Some("interlagos"));
        app.shared.stop.store(true, Relaxed);
    }

    /// Desenha as telas em PNG sem abrir janela: útil com um jogo aberto. Usa o banco de
    /// `SRA_DATA_DIR` (ou a demonstração, se ele estiver vazio) e grava em `SRA_TELAS`.
    #[test]
    #[ignore = "gera imagens, não verifica nada"]
    fn draw_screens() {
        let out = PathBuf::from(std::env::var("SRA_TELAS").expect("SRA_TELAS"));
        let ctx = Context::default();
        crate::theme::apply(&ctx);
        let mut app = App::new(&ctx, None).unwrap();
        if app.metas.is_empty() {
            app.load_demo();
        }
        let session = app.metas.iter().find(|m| m.kind == LapKind::Own).unwrap().session_id;
        let mut atlas = Atlas::default();
        let mut shot = |app: &mut App, name: &str| {
            for _ in 0..4 {
                atlas.frame(app, &ctx, false);
            }
            let img = atlas.frame(app, &ctx, true);
            save_png(&out.join(format!("{name}.png")), &img).unwrap();
        };
        app.view = View::Sessions;
        shot(&mut app, "sessoes");
        app.open_session(session);
        shot(&mut app, "sessao");
        app.pick = Some(Pick::Reference(0));
        shot(&mut app, "referencias");
        app.pick = None;
        let worst = app.pair.as_ref().unwrap().cmp.killers[0].corner;
        app.page = Page::Corner(Some(worst));
        shot(&mut app, "curva");
        app.pov.t += 3.0;
        app.pov.show_top();
        app.corner_tab = 0;
        shot(&mut app, "curva-cima");
        app.pov.t += 1.0;
        app.pov.zoom(3.0);
        shot(&mut app, "carro");
        app.page = Page::Corner(None);
        app.pov.zoom(1.0);
        shot(&mut app, "volta");
        app.view = View::Guide;
        app.guides.open = Some("monza");
        shot(&mut app, "guia");
        app.guides.mine = true;
        shot(&mut app, "guia-minhas");
        app.guides.open = Some("goiania");
        app.guides.mine = false;
        shot(&mut app, "guia-vazio");
        for id in ["lemans", "indianapolis", "nordschleife", "longbeach"] {
            app.guides.open = Some(id);
            shot(&mut app, &format!("guia-{id}"));
        }
        app.shared.stop.store(true, Relaxed);
    }

    /// O modelo do carro de vários ângulos, em uma imagem só.
    #[test]
    #[ignore = "gera imagens, não verifica nada"]
    fn draw_car() {
        let out = PathBuf::from(std::env::var("SRA_TELAS").expect("SRA_TELAS"));
        let ctx = Context::default();
        let mut atlas = Atlas::default();
        let img = atlas.paint(&ctx, true, |ui| {
            for (i, (turn, up)) in [
                (0.0f32, 2.7f32),
                (0.6, 2.2),
                (1.45, 1.2),
                (2.5, 2.0),
                (3.1, 1.4),
                (0.3, 7.0),
            ]
            .into_iter()
            .enumerate()
            {
                let mid = pos2(230.0 + (i % 3) as f32 * 450.0, 230.0 + (i / 3) as f32 * 410.0);
                let eye = [-8.0 * turn.cos(), up, 8.0 * turn.sin()];
                let len = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                let target = [0.0, 0.6, 0.0];
                let f: [f32; 3] = std::array::from_fn(|i| target[i] - eye[i]);
                let f = f.map(|v| v / len(f));
                let r = [-f[2], 0.0, f[0]];
                let r = r.map(|v| v / len(r));
                let u = [
                    r[1] * f[2] - r[2] * f[1],
                    r[2] * f[0] - r[0] * f[2],
                    r[0] * f[1] - r[1] * f[0],
                ];
                let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                let pose = crate::car3d::Pose {
                    at: [0.0; 3],
                    forward: [1.0, 0.0],
                    slope: 0.0,
                };
                let color = if i == 4 { crate::theme::REF } else { crate::theme::MINE };
                let car = crate::car3d::Car {
                    pose,
                    color,
                    fade: 0.0,
                    lift: 0.0,
                };
                let all = ui.max_rect();
                crate::car3d::draw(ui.painter(), Id::unique(("modelo", i)), all, &[car], |q| {
                    let d: [f32; 3] = std::array::from_fn(|i| q[i] - eye[i]);
                    Some((mid + vec2(dot(d, r), -dot(d, u)) * (640.0 / dot(d, f)), dot(d, f)))
                });
            }
        });
        save_png(&out.join("modelo.png"), &img).unwrap();
    }

    /// Imagem simples: o `ColorImage` do egui não deixa alterar os pixels.
    struct Img(usize, Vec<Color32>);

    #[derive(Default)]
    struct Atlas(std::collections::HashMap<TextureId, Img>);

    impl Atlas {
        /// Os quadros de aquecimento só acomodam o layout; não vale a pena pintá-los.
        fn frame(&mut self, app: &mut App, ctx: &Context, paint: bool) -> ColorImage {
            self.paint(ctx, paint, |ui| {
                eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest())
            })
        }

        fn paint(&mut self, ctx: &Context, paint: bool, mut draw: impl FnMut(&mut Ui)) -> ColorImage {
            let size = [1360usize, 860];
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(size[0] as f32, size[1] as f32))),
                // Pula as animações de abertura das janelas.
                time: Some(ctx.input(|i| i.time) + 1.0),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| draw(ui));
            for (id, d) in out
                .textures_delta
                .set
                .iter()
                .flat_map(|(id, all)| all.iter().map(move |d| (*id, d)))
            {
                let ImageData::Color(new) = &d.image;
                let (w, px) = (new.width(), new.pixels());
                match d.pos {
                    None => drop(self.0.insert(id, Img(w, px.to_vec()))),
                    Some([x, y]) => {
                        let old = self.0.get_mut(&id).unwrap();
                        for (row, line) in px.chunks(w).enumerate() {
                            let to = (y + row) * old.0 + x;
                            old.1[to..to + w].copy_from_slice(line);
                        }
                    }
                }
            }
            out.textures_delta.clear();
            let mut img = Img(size[0], vec![crate::theme::PAGE; size[0] * size[1]]);
            let shapes = if paint { out.shapes } else { Vec::new() };
            for prim in ctx.tessellate(shapes, out.pixels_per_point) {
                if let epaint::Primitive::Mesh(m) = prim.primitive {
                    raster(&mut img, &m, prim.clip_rect, &self.0[&m.texture_id]);
                }
            }
            ColorImage::new(size, img.1)
        }
    }

    fn raster(img: &mut Img, m: &Mesh, clip: Rect, tex: &Img) {
        let (w, h) = (img.0, img.1.len() / img.0);
        for t in m.indices.chunks(3) {
            let v = [0, 1, 2].map(|i| m.vertices[t[i] as usize]);
            let q = v.map(|v| v.pos);
            let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
            let area = cross(q[1] - q[0], q[2] - q[0]);
            if area.abs() < 1e-6 {
                continue;
            }
            let b = Rect::from_points(&q).intersect(clip);
            let (x0, x1) = (
                b.left().floor().max(0.0) as usize,
                (b.right().ceil().max(0.0) as usize).min(w),
            );
            let (y0, y1) = (
                b.top().floor().max(0.0) as usize,
                (b.bottom().ceil().max(0.0) as usize).min(h),
            );
            for y in y0..y1 {
                for x in x0..x1 {
                    let c = pos2(x as f32 + 0.5, y as f32 + 0.5);
                    let k1 = cross(c - q[0], q[2] - q[0]) / area;
                    let k2 = cross(q[1] - q[0], c - q[0]) / area;
                    let k = [1.0 - k1 - k2, k1, k2];
                    if k.iter().any(|k| *k < 0.0) || !clip.contains(c) {
                        continue;
                    }
                    let mix = |f: &dyn Fn(usize) -> f32| (0..3).map(|i| f(i) * k[i]).sum::<f32>();
                    let at = |u: f32, n: usize| ((u * n as f32) as usize).min(n - 1);
                    let (tx, ty) = (
                        at(mix(&|i| v[i].uv.x), tex.0),
                        at(mix(&|i| v[i].uv.y), tex.1.len() / tex.0),
                    );
                    let texel = tex.1[ty * tex.0 + tx].to_array();
                    let src: [f32; 4] =
                        std::array::from_fn(|j| mix(&|i| v[i].color.to_array()[j] as f32) * texel[j] as f32 / 255.0);
                    let px = &mut img.1[y * w + x];
                    let old = px.to_array();
                    let new = |j: usize| (src[j] + old[j] as f32 * (1.0 - src[3] / 255.0)).min(255.0) as u8;
                    *px = Color32::from_rgb(new(0), new(1), new(2));
                }
            }
        }
    }
}
