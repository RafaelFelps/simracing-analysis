use crate::hotkey::{self, Hotkey};
use crate::overlay::OverlayCfg;
use crate::theme::*;
use crate::views::{self, pov::Pov, setups::SetupsView};
use anyhow::Result;
use eframe::egui::{self, *};
use serde::{Deserialize, Serialize};
use sra_core::analysis::{Comparison, Summary, compare, summarize};
use sra_core::coaching::Flow;
use sra_core::live::LiveRef;
use sra_core::model::*;
use sra_core::service::{self, Event, Shared};
use sra_core::setups::{self, Roots};
use sra_core::storage::Db;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, atomic::Ordering::Relaxed, mpsc};
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Live,
    Sessions,
    Analysis,
    Coaching,
    Guide,
    Pov,
    Setups,
    Config,
}

const MENU: [(View, &str); 8] = [
    (View::Live, "Ao vivo"),
    (View::Sessions, "Sessões"),
    (View::Analysis, "Análise"),
    (View::Coaching, "Coaching"),
    (View::Guide, "Guia de pista"),
    (View::Pov, "Onboard"),
    (View::Setups, "Setups"),
    (View::Config, "Configurações"),
];

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub roots: HashMap<String, PathBuf>,
    pub watch_dir: Option<PathBuf>,
    pub auto_install: bool,
}

/// Par de voltas carregado, compartilhado por Análise, Coaching e Onboard.
pub struct Pair {
    pub mine: LapMeta,
    pub reference: LapMeta,
    pub cmp: Comparison,
    pub window: crate::charts::Span,
}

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
    pub sim_filter: Option<Sim>,
    pub session: Option<i64>,
    pub summary: Option<(i64, usize, Option<Summary>)>,
    pub mine_id: Option<i64>,
    pub ref_id: Option<i64>,
    pub pair: Option<Pair>,
    pub guide: Option<LiveRef>,
    pub guide_window: crate::charts::Span,
    pub flows: Vec<Flow>,
    pub pov: Pov,
    pub setups: SetupsView,
    pub settings: Settings,
    pub roots: Roots,
    overlay: Option<Child>,
    want_key: Arc<Mutex<Hotkey>>,
    keys: mpsc::Receiver<()>,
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
        let settings: Settings = db.get("settings")?.unwrap_or_default();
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
            sim_filter: None,
            session: None,
            summary: None,
            mine_id: None,
            ref_id: None,
            pair: None,
            guide: None,
            guide_window: crate::charts::Span::full(1.0),
            pov: Pov::default(),
            setups: SetupsView::default(),
            roots: Roots::new(),
            settings,
            overlay: None,
            want_key,
            keys,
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
            match own
                .max_by_key(|m| (m.recorded_at, m.lap_number))
                .map(|m| (m.id, m.session_id))
            {
                Some((id, session)) => {
                    app.analyze(id);
                    app.session = Some(session);
                }
                None => app.load_demo(),
            }
            app.start_flow();
        }
        Ok(app)
    }

    pub fn refresh_roots(&mut self) {
        self.roots = setups::detect_roots();
        for (code, path) in &self.settings.roots {
            if let Some(sim) = Sim::from_code(code) {
                self.roots.insert(sim, path.clone());
            }
        }
    }

    pub fn save_settings(&mut self) {
        let r = self.db.put("settings", &self.settings);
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
            if self.overlay_on() {
                let mut c = OverlayCfg::load(&self.db);
                c.hidden = !c.hidden;
                self.save_overlay_cfg(&c);
            } else {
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
        self.summary = None;
        self.guide = None;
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
        let fits = self
            .ref_id
            .and_then(|r| self.meta(r))
            .is_some_and(|r| r.same_track(&m) && r.id != id);
        if !fits {
            let r = self.db.reference_for(&m);
            let chosen = self.check(r).flatten().map(|l| l.meta.id).filter(|r| *r != id);
            self.ref_id = chosen.or_else(|| {
                self.metas
                    .iter()
                    .filter(|o| o.id != id && o.same_track(&m) && o.clean())
                    .min_by(|a, b| a.time.total_cmp(&b.time))
                    .map(|o| o.id)
            });
        }
        self.view = View::Analysis;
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
        self.pov = Pov::default();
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
        self.view = MENU[s.step.min(MENU.len() - 1)].0;
        self.pov.t = 24.0;
        s.frames += 1;
        // O painel ao vivo precisa de alguns segundos de volta para ter o que mostrar.
        let wait = if s.step == 0 { 240 } else { 15 };
        if s.frames == wait {
            let path = s.dir.join(format!(
                "{}-{}.png",
                s.step + 1,
                [
                    "ao-vivo",
                    "sessoes",
                    "analise",
                    "coaching",
                    "guia",
                    "onboard",
                    "setups",
                    "configuracoes"
                ][s.step]
            ));
            ctx.request_screenshot(move |img| {
                let _ = save_png(&path, &img);
            });
        }
        if s.frames > wait + 15 {
            s.step += 1;
            s.frames = 0;
            if s.step == MENU.len() {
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
        let playing = self.view == View::Pov && self.pov.playing;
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
                View::Sessions => views::sessions::show(self, ui),
                View::Analysis => views::analysis::show(self, ui),
                View::Coaching => views::coaching::show(self, ui),
                View::Guide => views::guide::show(self, ui, &live),
                View::Pov => views::pov::show(self, ui),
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
        app.shared.stop.store(true, Relaxed);
    }
}
