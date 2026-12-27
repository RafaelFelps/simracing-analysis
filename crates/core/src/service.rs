//! Thread que detecta o jogo, lê a telemetria e grava as voltas.

use crate::model::*;
use crate::recorder::Recorder;
use crate::sims::{self, Reader};
use crate::storage::Db;
use crate::turn::Turn;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Live {
    pub sim: Option<Sim>,
    pub frame: Option<Frame>,
    /// (distância, velocidade em km/h) da volta em andamento.
    pub trace: Vec<(f32, f32)>,
}

pub enum Event {
    Lap(LapMeta),
    StepDone(String),
    Error(String),
}

#[derive(Default)]
pub struct Shared {
    pub live: Mutex<Live>,
    pub demo: AtomicBool,
    pub stop: AtomicBool,
}

impl Shared {
    pub fn snapshot(&self) -> Live {
        self.live.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// Quanto tempo uma pausa ainda pode continuar a mesma volta e a mesma sessão.
const PAUSE: Duration = Duration::from_secs(30 * 60);

/// `record` = falso só observa (é o caso do processo do overlay).
pub fn spawn(shared: Arc<Shared>, record: Option<Sender<Event>>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || run(&shared, record))
}

fn run(shared: &Shared, events: Option<Sender<Event>>) {
    let send = |e| {
        if let Some(tx) = &events {
            let _ = tx.send(e);
        }
    };
    let db = events.as_ref().and_then(|_| match Db::open_default() {
        Ok(db) => Some(db),
        Err(e) => {
            send(Event::Error(format!("As voltas não serão gravadas: {e:#}")));
            None
        }
    });
    let mut turn = Turn::new(&crate::data_dir(), "gravando.lock");
    let mut active: Option<(Sim, Box<dyn Reader>, Recorder, Instant)> = None;
    // Gravação de um jogo que parou de publicar: pausa, menu ou fechado.
    let mut paused: Option<(Sim, Recorder, Instant)> = None;
    while !shared.stop.load(Relaxed) {
        let demo = shared.demo.load(Relaxed);
        if active.as_ref().is_some_and(|a| (a.0 == Sim::Demo) != demo) {
            active = None;
        }
        let Some((sim, reader, rec, last)) = &mut active else {
            *shared.live.lock().unwrap_or_else(|e| e.into_inner()) = Live::default();
            active = find(demo).map(|(s, r)| {
                let kept = paused.take().filter(|p| p.0 == s && p.2.elapsed() < PAUSE);
                (s, r, kept.map_or_else(|| Recorder::new(s), |p| p.1), Instant::now())
            });
            if active.is_none() {
                std::thread::sleep(Duration::from_secs(1));
            }
            continue;
        };
        let sim = *sim;
        match reader.poll() {
            Some(frame) => {
                *last = Instant::now();
                for mut lap in rec.push(&frame) {
                    let Some(db) = &db else { break };
                    if !turn.mine() {
                        break;
                    }
                    match db.save_lap(&mut lap) {
                        Ok(_) => {
                            advance_flows(db, &lap, &send);
                            send(Event::Lap(lap.meta));
                        }
                        Err(e) => send(Event::Error(format!("Falha ao gravar a volta: {e:#}"))),
                    }
                }
                let trace = rec
                    .current()
                    .iter()
                    .step_by(4)
                    .map(|s| (s.dist, s.speed * 3.6))
                    .collect();
                *shared.live.lock().unwrap_or_else(|e| e.into_inner()) = Live {
                    sim: Some(sim),
                    frame: Some(frame),
                    trace,
                };
            }
            // Segurar o mapeamento aberto o mantém vivo depois que o jogo fecha.
            None if last.elapsed() > Duration::from_secs(5) => {
                paused = active.take().map(|a| (a.0, a.2, Instant::now()));
                std::thread::sleep(Duration::from_secs(1));
            }
            None => {}
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Um mapeamento aberto não basta: exige um frame, para não prender em um jogo parado.
fn find(demo: bool) -> Option<(Sim, Box<dyn Reader>)> {
    if demo {
        return sims::open(Sim::Demo).map(|r| (Sim::Demo, r));
    }
    Sim::GAMES.into_iter().find_map(|sim| {
        let mut r = sims::open(sim)?;
        r.poll()?;
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(20));
            if r.poll().is_some() {
                return Some((sim, r));
            }
        }
        None
    })
}

fn advance_flows(db: &Db, lap: &Lap, send: &impl Fn(Event)) {
    let Ok(mut flows) = db.flows() else { return };
    let mut changed = false;
    for f in &mut flows {
        if !f.applies_to(&lap.meta) {
            continue;
        }
        let (Some(i), Ok(reference)) = (f.current(), db.lap(f.reference_id)) else {
            continue;
        };
        if f.record(lap, &reference) {
            send(Event::StepDone(format!("Etapa concluída: {}", f.steps[i].corner)));
        }
        changed = true;
    }
    if changed && let Err(e) = db.save_flows(&flows) {
        send(Event::Error(format!("Falha ao salvar o coaching: {e:#}")));
    }
}
