//! Estado do app, compartilhado por contexto entre as telas.

use crate::scene::Look;
use anyhow::Result;
use dioxus::prelude::*;
use sra_core::analysis::{Comparison, Corner, Grid, compare};
use sra_core::coaching::Flow;
use sra_core::hotkey::{self, Hotkey};
use sra_core::model::*;
use sra_core::overlay::{self, OverlayCfg};
use sra_core::service::{self, Event, Live, Shared};
use sra_core::settings::{Settings, new_setups};
use sra_core::setups::{self, Roots, Setup};
use sra_core::storage::Db;
use sra_core::turn::Turn;
use std::ops::Deref;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::{Arc, Mutex, atomic::Ordering::Relaxed, mpsc};
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, PartialEq)]
pub enum Route {
    Live,
    Sessions,
    Session,
    /// Uma curva, ou a volta inteira.
    Corner(Option<usize>),
    Coaching,
    Guide,
    Setups,
    Settings,
}

/// Valor caro de comparar: igual só quando é o mesmo.
pub struct Same<T>(Rc<T>);

impl<T> Same<T> {
    pub fn new(v: T) -> Self {
        Same(Rc::new(v))
    }
}
impl<T> Clone for Same<T> {
    fn clone(&self) -> Self {
        Same(self.0.clone())
    }
}
impl<T> PartialEq for Same<T> {
    fn eq(&self, o: &Self) -> bool {
        Rc::ptr_eq(&self.0, &o.0)
    }
}
impl<T> Deref for Same<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

/// O traçado e as curvas, para os mapas.
pub struct Track {
    pub pos: Vec<[f32; 2]>,
    pub corners: Vec<Corner>,
}

impl Track {
    pub fn new(g: &Grid, corners: &[Corner]) -> Same<Track> {
        let pos = if g.has_pos() {
            g.pos.iter().map(|p| [p[0], p[2]]).collect()
        } else {
            Vec::new()
        };
        Same::new(Track {
            pos,
            corners: corners.to_vec(),
        })
    }
}

/// A volta escolhida e a referência, já comparadas.
pub struct PairData {
    pub mine: LapMeta,
    pub reference: LapMeta,
    pub cmp: Comparison,
    pub track: Same<Track>,
    /// Tempo perdido em cada curva, na ordem da pista.
    pub losses: Vec<f32>,
}
pub type Pair = Same<PairData>;

#[derive(Clone, PartialEq)]
pub enum Act {
    Lap(i64),
    Session(i64),
    Flow(usize),
    Setup(i64),
    Demo,
}

#[derive(Clone, PartialEq)]
pub struct Toast {
    pub id: usize,
    pub text: String,
    pub error: bool,
}

/// Filtros da lista de sessões; vazio = todos.
#[derive(Clone, PartialEq, Default)]
pub struct Filter {
    pub sim: String,
    pub track: String,
    pub class: String,
    pub car: String,
    pub kind: String,
    pub days: String,
    pub fastest: bool,
    pub cards: bool,
}

#[derive(Clone, Copy)]
pub struct App {
    db: CopyValue<Rc<Db>>,
    pub shared: CopyValue<Arc<Shared>>,
    pub route: Signal<Route>,
    pub metas: Signal<Rc<Vec<LapMeta>>>,
    pub flows: Signal<Vec<Flow>>,
    pub setups: Signal<Vec<Setup>>,
    pub mine: Signal<Option<i64>>,
    pub reference: Signal<Option<i64>>,
    pub pair: Memo<Option<Pair>>,
    pub live: Signal<Live>,
    /// Jogo aberto e se ele está na pista; muda pouco, ao contrário de `live`.
    pub game: Signal<(Option<Sim>, bool)>,
    pub demo: Signal<bool>,
    pub toasts: Signal<Vec<Toast>>,
    pub confirm: Signal<Option<(String, Act)>>,
    pub filter: Signal<Filter>,
    overlay: CopyValue<Option<Child>>,
    pub overlay_on: Signal<bool>,
    /// Câmera da reprodução: vale para todas as curvas.
    pub look: Signal<Look>,
    /// As voltas que a cena 3D desenha.
    pub shown: Signal<Option<Pair>>,
    /// Esperando a nova combinação de teclas; o atalho antigo fica sem efeito.
    pub capturing: Signal<bool>,
    key: CopyValue<Arc<Mutex<Hotkey>>>,
    /// Data dos executáveis ao abrir, para notar uma atualização com o app aberto.
    built: CopyValue<[Option<SystemTime>; 2]>,
}

pub fn use_app() -> App {
    use_context()
}

/// Cria o estado, a thread de gravação e o laço que traz as novidades para a tela.
pub fn provide(db: Db) -> App {
    let db = Rc::new(db);
    let shared = Arc::new(Shared::default());
    let (tx, rx) = mpsc::channel();
    service::spawn(shared.clone(), Some(tx));
    let metas = Signal::new(Rc::new(db.metas().unwrap_or_default()));
    let (mine, reference) = (Signal::new(None), Signal::new(None));
    let loader = db.clone();
    let pair = Memo::new(move || {
        let (a, b): (i64, i64) = (mine()?, reference()?);
        let (m, r) = (loader.lap(a).ok()?, loader.lap(b).ok()?);
        let cmp = compare(&m, &r);
        let mut losses = vec![0.0; cmp.corners.len()];
        for k in &cmp.killers {
            losses[k.corner] = k.loss;
        }
        Some(Same::new(PairData {
            track: Track::new(&cmp.reference, &cmp.corners),
            mine: m.meta,
            reference: r.meta,
            losses,
            cmp,
        }))
    });
    let key = Arc::new(Mutex::new(OverlayCfg::load(&db).hotkey));
    let (key_tx, keys) = mpsc::channel();
    hotkey::listen(key.clone(), key_tx, || {});
    let mut app = App {
        flows: Signal::new(db.flows().unwrap_or_default()),
        setups: Signal::new(db.setups().unwrap_or_default()),
        db: CopyValue::new(db),
        shared: CopyValue::new(shared),
        route: Signal::new(Route::Sessions),
        metas,
        mine,
        reference,
        pair,
        live: Signal::new(Live::default()),
        game: Signal::new((None, false)),
        demo: Signal::new(false),
        toasts: Signal::new(Vec::new()),
        confirm: Signal::new(None),
        filter: Signal::new(Filter::default()),
        overlay: CopyValue::new(None),
        overlay_on: Signal::new(false),
        look: Signal::new(Look {
            camera: "tras".into(),
            zoom: 1.0,
            pedals: false,
            together: true,
        }),
        shown: Signal::new(None),
        capturing: Signal::new(false),
        key: CopyValue::new(key),
        built: CopyValue::new(dates()),
    };
    // Um app fechado no meio da edição deixaria o overlay cobrindo a tela.
    if app.overlay_cfg().moving && !overlay_taken() {
        app.edit_cfg(|c| c.moving = false);
    }
    spawn(app.follow(rx, keys));
    provide_context(app)
}

impl App {
    async fn follow(mut self, rx: mpsc::Receiver<Event>, keys: mpsc::Receiver<()>) {
        let mut turn = Turn::new(&sra_core::data_dir(), "atalho.lock");
        let mut version = self.db().version();
        let mut tick = 0u32;
        loop {
            tokio::time::sleep(Duration::from_millis(66)).await;
            while let Ok(e) = rx.try_recv() {
                match e {
                    Event::Lap(m) if m.kind == LapKind::Own => {
                        self.info(format!("Volta {} gravada: {}", m.lap_number, fmt_time(m.time)))
                    }
                    Event::Lap(_) => {}
                    Event::StepDone(s) => self.info(s),
                    Event::Error(s) => self.error(s),
                }
            }
            while keys.try_recv().is_ok() {
                self.shortcut(&mut turn);
            }
            let live = self.shared.read().snapshot();
            let game = (live.sim, live.frame.as_ref().is_some_and(|f| f.live));
            if *self.game.peek() != game {
                self.game.set(game);
                self.live.set(live);
            } else if game.0.is_some() && *self.route.peek() == Route::Live {
                self.live.set(live);
            }
            tick += 1;
            if tick.is_multiple_of(75) {
                self.watch();
            }
            if tick.is_multiple_of(15) {
                // A troca também pode ser feita no painel do overlay.
                *self.key.read().lock().unwrap_or_else(|e| e.into_inner()) = self.overlay_cfg().hotkey;
                let v = self.db().version();
                if v != version {
                    version = v;
                    self.reload();
                }
                let on = self
                    .overlay
                    .write()
                    .as_mut()
                    .is_some_and(|c| matches!(c.try_wait(), Ok(None)));
                if *self.overlay_on.peek() != on {
                    self.overlay_on.set(on);
                }
            }
        }
    }

    fn shortcut(&mut self, turn: &mut Turn) {
        if *self.capturing.peek() {
        } else if *self.overlay_on.peek() {
            self.edit_cfg(|c| c.hidden = !c.hidden);
        } else if !overlay_taken() && turn.mine() {
            // Com o overlay de outro app ligado, quem atende é ele.
            self.start_overlay();
        }
    }

    /// Importa o que aparecer de novo na pasta vigiada.
    fn watch(&mut self) {
        let Some(dir) = self.settings().watch_dir else { return };
        let found = new_setups(&self.db(), &dir, &self.roots());
        let found = self.check(found).unwrap_or_default();
        if !found.is_empty() {
            self.import_setups(found, None);
        }
    }

    /// Arquivos soltos na janela: voltas vão para o histórico e o resto, para os setups.
    pub fn dropped(&mut self, files: Vec<PathBuf>) {
        let (laps, others) = split(files);
        if !laps.is_empty() {
            self.import_laps(laps);
        }
        if !others.is_empty() {
            self.import_setups(others, None);
            self.route.set(Route::Setups);
        }
    }

    pub fn db(&self) -> Rc<Db> {
        self.db.read().clone()
    }

    pub fn info(&mut self, s: impl Into<String>) {
        self.toast(s.into(), false);
    }

    pub fn error(&mut self, s: impl Into<String>) {
        self.toast(s.into(), true);
    }

    fn toast(&mut self, text: String, error: bool) {
        let mut toasts = self.toasts;
        let id = toasts.peek().last().map_or(0, |t| t.id + 1);
        toasts.write().push(Toast { id, text, error });
        dioxus::core::spawn_forever(async move {
            tokio::time::sleep(Duration::from_secs(if error { 9 } else { 5 })).await;
            toasts.write().retain(|t| t.id != id);
        });
    }

    /// Mostra o erro ao usuário e segue.
    pub fn check<T>(&mut self, r: Result<T>) -> Option<T> {
        r.map_err(|e| self.error(format!("{e:#}"))).ok()
    }

    pub fn reload(&mut self) {
        let db = self.db();
        if let Some(m) = self.check(db.metas()) {
            let gone = |id: Option<i64>| id.is_some_and(|i| !m.iter().any(|x| x.id == i));
            if gone(*self.mine.peek()) {
                self.mine.set(None);
            }
            if gone(*self.reference.peek()) {
                self.reference.set(None);
            }
            self.metas.set(Rc::new(m));
        }
        if let Some(f) = self.check(db.flows()) {
            self.flows.set(f);
        }
        if let Some(s) = self.check(db.setups()) {
            self.setups.set(s);
        }
    }

    pub fn meta(&self, id: i64) -> Option<LapMeta> {
        self.metas.read().iter().find(|m| m.id == id).cloned()
    }

    /// Voltas do piloto na sessão, em ordem.
    pub fn session_laps(&self, session: i64) -> Vec<LapMeta> {
        let own = |m: &&LapMeta| m.session_id == session && m.kind == LapKind::Own;
        self.metas.read().iter().filter(own).cloned().collect()
    }

    /// Abre a sessão na melhor volta limpa dela.
    pub fn open_session(&mut self, session: i64) {
        let laps = self.session_laps(session);
        let best = laps.iter().min_by(|a, b| {
            let key = |m: &LapMeta| (!m.clean(), m.pit);
            key(a).cmp(&key(b)).then(a.time.total_cmp(&b.time))
        });
        match best {
            Some(m) => {
                self.reference.set(None);
                self.analyze(m.id);
                self.route.set(Route::Session);
            }
            None => self.route.set(Route::Sessions),
        }
    }

    /// Escolhe a volta a analisar e, se preciso, uma referência compatível.
    pub fn analyze(&mut self, id: i64) {
        let Some(m) = self.meta(id) else { return };
        let fits = (*self.reference.peek())
            .and_then(|r| self.meta(r))
            .is_some_and(|r| r.same_track(&m) && r.id != id);
        if !fits {
            let found = self.db().reference_for(&m);
            let chosen = self.check(found).flatten().map(|l| l.meta.id).filter(|r| *r != id);
            let other = chosen.or_else(|| {
                // De preferência limpa e da mesma categoria; na falta, qualquer uma que não seja de boxes.
                let metas = self.metas.read();
                let same = metas.iter().filter(|o| o.id != id && o.same_track(&m) && !o.pit);
                same.min_by(|a, b| {
                    let rank = |o: &LapMeta| (!o.valid, o.class != m.class);
                    rank(a).cmp(&rank(b)).then(a.time.total_cmp(&b.time))
                })
                .map(|o| o.id)
            });
            // Sem outra volta na pista, a tela abre comparando a volta com ela mesma.
            self.reference.set(Some(other.unwrap_or(id)));
        }
        self.mine.set(Some(id));
    }

    pub fn load_demo(&mut self) {
        let db = self.db();
        self.check(db.delete_sim(Sim::Demo));
        for mut lap in sra_core::demo::session() {
            self.check(db.save_lap(&mut lap));
        }
        self.reload();
    }

    pub fn set_demo(&mut self, on: bool) {
        self.shared.read().demo.store(on, Relaxed);
        self.demo.set(on);
        if *self.overlay_on.peek() {
            self.stop_overlay();
            self.start_overlay();
        }
    }

    pub fn start_flow(&mut self) {
        let (Some(a), Some(b)) = (*self.mine.peek(), *self.reference.peek()) else {
            return;
        };
        let db = self.db();
        let laps = db.lap(a).and_then(|m| Ok((m, db.lap(b)?)));
        let Some((m, r)) = self.check(laps) else { return };
        let Some(f) = Flow::new(&m, &r) else {
            return self.info("Você já está no ritmo dessa referência. Escolha uma mais rápida.");
        };
        // Relê do banco: a thread de gravação também atualiza os treinos.
        let Some(mut flows) = self.check(db.flows()) else {
            return;
        };
        flows.retain(|o| (o.sim, &o.track, &o.layout, &o.car) != (f.sim, &f.track, &f.layout, &f.car));
        flows.insert(0, f);
        self.check(db.save_flows(&flows));
        self.flows.set(flows);
        self.route.set(Route::Coaching);
    }

    pub fn run(&mut self, act: Act) {
        let db = self.db();
        let session = (*self.mine.peek()).and_then(|i| self.meta(i)).map(|m| m.session_id);
        let r = match act {
            Act::Lap(id) => db.delete_lap(id),
            Act::Session(s) => {
                let ids: Vec<i64> = self
                    .metas
                    .peek()
                    .iter()
                    .filter(|m| m.session_id == s)
                    .map(|m| m.id)
                    .collect();
                ids.into_iter().try_for_each(|id| db.delete_lap(id))
            }
            Act::Flow(i) => db.flows().and_then(|mut f| {
                if i < f.len() {
                    f.remove(i);
                }
                db.save_flows(&f)
            }),
            Act::Setup(id) => {
                let list = self.setups.peek().clone();
                let file = list.into_iter().find(|s| s.id == id).map(|s| s.file);
                // Só a cópia da biblioteca; o que já foi instalado no jogo permanece.
                if let Some(f) = file.filter(|f| f.starts_with(library()) && f.exists()) {
                    let _ = std::fs::remove_file(f);
                }
                db.delete_setup(id)
            }
            Act::Demo => db.delete_sim(Sim::Demo).and_then(|_| {
                let mut f = db.flows()?;
                f.retain(|f| f.sim != Sim::Demo);
                db.save_flows(&f)
            }),
        };
        self.check(r);
        self.reload();
        // A volta aberta foi excluída: mostra outra da mesma sessão, ou volta para a lista.
        if self.mine.peek().is_none() && matches!(*self.route.peek(), Route::Session | Route::Corner(_)) {
            match session {
                Some(s) => self.open_session(s),
                None => self.route.set(Route::Sessions),
            }
        }
    }

    pub fn import_laps(&mut self, paths: Vec<PathBuf>) {
        let db = self.db();
        for p in paths {
            let r = std::fs::read(&p)
                .map_err(Into::into)
                .and_then(|b| sra_core::lapfile::decode(&b))
                .and_then(|mut l| {
                    l.meta.kind = LapKind::Imported;
                    db.save_lap(&mut l)?;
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
        self.reload();
    }

    pub fn export_lap(&mut self, m: &LapMeta) {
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
            .db()
            .lap(m.id)
            .and_then(|l| sra_core::lapfile::encode(&l))
            .and_then(|b| std::fs::write(&path, b).map_err(Into::into));
        if self.check(r).is_some() {
            self.info(format!("Volta salva em {}", path.display()));
        }
    }

    pub fn settings(&self) -> Settings {
        Settings::load(&self.db())
    }

    pub fn edit_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let mut s = self.settings();
        change(&mut s);
        self.check(s.save(&self.db()));
    }

    pub fn roots(&self) -> Roots {
        self.settings().all_roots()
    }

    pub fn import_setups(&mut self, paths: Vec<PathBuf>, hint: Option<Sim>) {
        let (db, roots, auto) = (self.db(), self.roots(), self.settings().auto_install);
        for p in paths {
            let Some(found) = self.check(setups::import(&p, hint, &roots, &library())) else {
                continue;
            };
            let n = found.len();
            let mut installed = 0;
            for mut s in found {
                if auto && s.missing().is_none() {
                    installed += self.check(setups::install(&mut s, &roots)).is_some() as usize;
                }
                self.check(db.save_setup(&mut s));
            }
            let done = if n == 1 {
                "1 setup importado".into()
            } else {
                format!("{n} setups importados")
            };
            self.info(match installed {
                0 => done,
                1 => format!("{done}, 1 instalado"),
                k => format!("{done}, {k} instalados"),
            });
        }
        self.reload();
    }

    pub fn install(&mut self, mut s: Setup) {
        let r = setups::install(&mut s, &self.roots());
        if let Some(to) = self.check(r) {
            self.check(self.db().save_setup(&mut s));
            self.info(format!("Instalado em {}", to.display()));
            self.reload();
        }
    }

    pub fn save_setup(&mut self, mut s: Setup) {
        self.check(self.db().save_setup(&mut s));
        self.reload();
    }

    /// O overlay também grava esta configuração, então ela é sempre lida do banco.
    pub fn overlay_cfg(&self) -> OverlayCfg {
        OverlayCfg::load(&self.db())
    }

    pub fn edit_cfg(&mut self, change: impl FnOnce(&mut OverlayCfg)) {
        let mut c = self.overlay_cfg();
        change(&mut c);
        self.check(self.db().put("overlay", &c));
    }

    pub fn toggle_overlay(&mut self) {
        if *self.overlay_on.peek() {
            self.stop_overlay();
        } else {
            self.start_overlay();
        }
    }

    /// Abre o modo de edição sobre a tela.
    pub fn edit_overlay(&mut self) {
        self.edit_cfg(|c| c.moving = true);
        if !*self.overlay_on.peek() {
            self.start_overlay();
        }
    }

    fn start_overlay(&mut self) {
        if overlay_taken() {
            return self.error("O overlay já foi ligado por outro app aberto.");
        }
        // O overlay sairia de outra versão, e as configurações não bateriam.
        if *self.built.read() != dates() {
            return self.error("O app foi atualizado. Feche e abra de novo para usar o overlay.");
        }
        self.edit_cfg(|c| c.hidden = false);
        // O overlay continua sendo o do app atual, que fica na mesma pasta.
        let Some(exe) = overlay_exe().filter(|p| p.exists()) else {
            return self.error("Não achei o simracing-analysis.exe nesta pasta. O overlay faz parte dele.");
        };
        let mut c = Command::new(exe);
        c.arg("--overlay");
        if *self.demo.peek() {
            c.arg("--demo");
        }
        // O overlay encerra quando este pipe fecha, inclusive se o app travar.
        let r = c.stdin(Stdio::piped()).spawn().map_err(Into::into);
        let child = self.check(r);
        self.overlay_on.set(child.is_some());
        self.overlay.set(child);
    }

    fn stop_overlay(&mut self) {
        if let Some(mut c) = self.overlay.write().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        self.overlay_on.set(false);
        self.edit_cfg(|c| c.moving = false);
    }
}

fn overlay_taken() -> bool {
    Turn::taken(&sra_core::data_dir(), overlay::LOCK)
}

fn overlay_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.with_file_name("simracing-analysis.exe"))
}

fn dates() -> [Option<SystemTime>; 2] {
    let date = |p: Option<PathBuf>| std::fs::metadata(p?).ok()?.modified().ok();
    [date(std::env::current_exe().ok()), date(overlay_exe())]
}

/// (voltas, outros)
fn split(files: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
    files
        .into_iter()
        .partition(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("srlap")))
}

fn library() -> PathBuf {
    sra_core::data_dir().join("setups")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_laps_are_told_from_setups() {
        let (laps, others) = split(["a.srlap", "b.SRLAP", "c.svm", "pasta"].map(PathBuf::from).into());
        assert_eq!((laps.len(), others.len()), (2, 2));
    }
}
