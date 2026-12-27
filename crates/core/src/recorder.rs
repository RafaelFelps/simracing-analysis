//! Transforma o fluxo de frames em voltas completas.

use crate::model::*;
use std::collections::HashMap;

/// Distância mínima entre amostras, em metros.
const MIN_STEP: f32 = 1.0;
/// Quanto esperar o tempo oficial do jogo depois de cruzar a linha.
const OFFICIAL_WAIT: f32 = 1.5;

#[derive(Default)]
struct Trace {
    lap_number: i32,
    started: bool,
    broken: bool,
    samples: Vec<Sample>,
    valid: bool,
    pit: bool,
    fuel_start: f32,
    time: f32,
}

impl Trace {
    fn new(lap_number: i32) -> Self {
        Trace {
            lap_number,
            valid: true,
            ..Default::default()
        }
    }

    fn push(&mut self, s: Sample, len: f32) {
        if self.broken || len <= 0.0 {
            return;
        }
        if !self.started {
            // Só começa perto da linha; quem conecta no meio da volta espera a próxima.
            if s.dist < len * 0.05 && s.t < 60.0 {
                self.started = true;
                self.samples.push(s);
                self.time = s.t;
            }
            return;
        }
        let last = *self.samples.last().unwrap();
        // A distância pode oscilar para o outro lado da linha antes da troca de volta.
        if s.dist > len * 0.9 && last.dist < len * 0.1 || s.dist < len * 0.1 && last.dist > len * 0.9 {
            return;
        }
        // Teleporte (volta aos boxes, reinício) invalida a gravação.
        if (s.dist - last.dist).abs() > 250.0 || s.t + 1.0 < last.t {
            self.broken = true;
            return;
        }
        self.time = s.t;
        if s.dist >= last.dist + MIN_STEP && s.t > last.t {
            self.samples.push(s);
        }
    }

    fn complete(&self, len: f32) -> bool {
        self.started
            && !self.broken
            && self.samples.len() > 50
            && self.samples.last().is_some_and(|s| s.dist > len * 0.97)
    }
}

/// Um rival na pista. `done` espera o tempo oficial, que chega depois da linha.
struct RivalTrace {
    cur: Trace,
    last_lap: f32,
    done: Option<(Lap, f32)>,
}

struct Pending {
    lap: Lap,
    prev_last: f32,
    waited: f32,
}

pub struct Recorder {
    sim: Sim,
    key: (String, String, String, String),
    session_id: i64,
    cur: Option<Trace>,
    prev_last: f32,
    prev_time: f32,
    pending: Option<Pending>,
    rivals: HashMap<i32, RivalTrace>,
    /// O melhor tempo de rival em cada categoria.
    best_rival: HashMap<String, f32>,
    /// `Some(true)` se o eixo z do jogo precisa ser espelhado para o mapa.
    mirror: Option<bool>,
}

impl Recorder {
    pub fn new(sim: Sim) -> Self {
        Recorder {
            sim,
            key: Default::default(),
            session_id: 0,
            cur: None,
            prev_last: 0.0,
            prev_time: 0.0,
            pending: None,
            rivals: HashMap::new(),
            best_rival: HashMap::new(),
            mirror: None,
        }
    }

    /// Volta em andamento, para o traçado ao vivo.
    pub fn current(&self) -> &[Sample] {
        self.cur.as_ref().map_or(&[], |c| &c.samples)
    }

    pub fn push(&mut self, f: &Frame) -> Vec<Lap> {
        let mut out = Vec::new();
        if !f.live || f.track_length < 100.0 {
            return out;
        }
        let key = (f.track.clone(), f.layout.clone(), f.car.clone(), f.session.clone());
        if key != self.key {
            out.extend(self.pending.take().map(|p| p.lap));
            // Garante ids distintos mesmo com duas sessões no mesmo segundo.
            self.session_id = crate::now_unix().max(self.session_id + 1);
            self.key = key;
            self.cur = None;
            self.rivals.clear();
            self.best_rival.clear();
        }

        let restarted = self.cur.as_ref().is_some_and(|c| f.lap_number < c.lap_number);
        if restarted {
            // A contagem voltou: é outra sessão, mesmo com o mesmo carro e pista.
            self.session_id = crate::now_unix().max(self.session_id + 1);
            self.cur = None;
            self.rivals.clear();
            self.best_rival.clear();
        }
        if self.cur.as_ref().is_none_or(|c| c.lap_number != f.lap_number) {
            if let Some(done) = self.cur.take()
                && done.complete(f.track_length)
            {
                let mut lap = self.finish(&done, f);
                self.normalize(&mut lap, true);
                if (f.last_lap - lap.meta.time).abs() < 0.5 && f.last_lap != self.prev_last {
                    self.official(&mut lap, f.last_lap);
                    out.push(lap);
                } else {
                    self.pending = Some(Pending {
                        lap,
                        prev_last: self.prev_last,
                        waited: 0.0,
                    });
                }
            }
            let mut t = Trace::new(f.lap_number);
            t.fuel_start = f.fuel;
            self.cur = Some(t);
        }
        if let Some(p) = &mut self.pending {
            p.waited += (f.lap_time - self.prev_time).clamp(0.0, 0.2);
            let official = f.last_lap != p.prev_last && (f.last_lap - p.lap.meta.time).abs() < 1.0;
            if official || p.waited > OFFICIAL_WAIT {
                let mut p = self.pending.take().unwrap();
                if official {
                    self.official(&mut p.lap, f.last_lap);
                } else if self.annulled(f.last_lap) {
                    p.lap.meta.valid = false;
                }
                out.push(p.lap);
            }
        }
        self.prev_last = f.last_lap;
        self.prev_time = f.lap_time;

        let cur = self.cur.as_mut().unwrap();
        cur.valid = match self.sim {
            // O LMU suspende a volta durante a análise e pode devolvê-la.
            Sim::Lmu => f.lap_valid,
            _ => cur.valid && f.lap_valid,
        };
        cur.pit |= f.in_pits;
        cur.push(
            Sample {
                dist: f.lap_dist,
                t: f.lap_time,
                speed: f.speed,
                throttle: f.throttle,
                brake: f.brake,
                steer: f.steer,
                gear: f.gear.clamp(-1, 20) as i8,
                rpm: f.rpm,
                pos: f.pos,
                lat_g: f.lat_g,
                long_g: f.long_g,
                abs: f.abs,
                tc: f.tc,
                tyre_temp: f.tyre_temp,
            },
            f.track_length,
        );
        out.extend(self.push_rivals(f));
        out
    }

    /// Guarda a volta do rival mais rápido de cada categoria na sessão: sozinho na sua, o
    /// piloto ainda tem com quem comparar.
    fn push_rivals(&mut self, f: &Frame) -> Vec<Lap> {
        let mut out = Vec::new();
        for r in &f.rivals {
            let t = self.rivals.entry(r.id).or_insert_with(|| RivalTrace {
                cur: Trace::new(r.lap_number),
                last_lap: r.last_lap,
                done: None,
            });
            if t.cur.lap_number != r.lap_number {
                let done = std::mem::replace(&mut t.cur, Trace::new(r.lap_number));
                t.done = (done.complete(f.track_length) && !done.pit).then(|| {
                    let mut lap = build(self.sim, f, &done, self.session_id);
                    lap.meta.kind = LapKind::Rival;
                    lap.meta.driver = r.driver.clone();
                    lap.meta.car = r.car.clone();
                    lap.meta.class = r.class.clone();
                    lap.meta.fuel_used = 0.0;
                    (lap, t.last_lap)
                });
            }
            t.last_lap = r.last_lap;
            let official =
                |(lap, before): &(Lap, f32)| r.last_lap != *before && (r.last_lap - lap.meta.time).abs() < 1.0;
            if t.done
                .as_ref()
                .is_some_and(|d| official(d) || r.lap_time > OFFICIAL_WAIT)
            {
                let done = t.done.take().unwrap();
                let timed = official(&done);
                let mut lap = done.0;
                if timed {
                    set_time(&mut lap, r.last_lap);
                }
                let annulled = self.sim == Sim::Lmu && r.last_lap < 0.0;
                let best = self.best_rival.get(&r.class).copied().unwrap_or(f32::INFINITY);
                if !annulled && lap.meta.time < best {
                    self.best_rival.insert(r.class.clone(), lap.meta.time);
                    out.push(lap);
                }
            }
            let trace = &mut t.cur;
            trace.pit |= r.in_pits;
            trace.push(
                Sample {
                    dist: r.lap_dist,
                    t: r.lap_time,
                    speed: r.speed,
                    throttle: r.throttle,
                    brake: r.brake,
                    steer: r.steer,
                    gear: r.gear.clamp(-1, 20) as i8,
                    rpm: r.rpm,
                    pos: r.pos,
                    ..Default::default()
                },
                f.track_length,
            );
        }
        for lap in &mut out {
            self.normalize(lap, false);
        }
        out
    }

    /// O LMU dá -1 no lugar do tempo quando anula a volta.
    fn annulled(&self, last_lap: f32) -> bool {
        self.sim == Sim::Lmu && last_lap < 0.0
    }

    fn official(&self, lap: &mut Lap, time: f32) {
        set_time(lap, time);
        // No LMU, ter tempo oficial é a prova de que a volta valeu.
        lap.meta.valid |= self.sim == Sim::Lmu;
    }

    fn finish(&self, t: &Trace, f: &Frame) -> Lap {
        let mut lap = build(self.sim, f, t, self.session_id);
        lap.meta.fuel_used = (t.fuel_start - f.fuel).max(0.0);
        lap
    }

    /// Os jogos usam sistemas de coordenadas com lateralidade diferente. O mapa quer
    /// curva à direita = sentido horário; o volante diz qual é o lado certo.
    fn normalize(&mut self, lap: &mut Lap, own: bool) {
        if own && let Some(m) = needs_mirror(&lap.samples) {
            self.mirror = Some(m);
        }
        let mirror = self.mirror.unwrap_or(matches!(self.sim, Sim::Lmu | Sim::Ams2));
        if mirror {
            for s in &mut lap.samples {
                s.pos[2] = -s.pos[2];
            }
        }
    }
}

/// Compara o sentido das curvas no traçado com o do volante.
pub fn needs_mirror(samples: &[Sample]) -> Option<bool> {
    let pts: Vec<&Sample> = samples.iter().step_by(10).collect();
    let (mut agree, mut total) = (0.0f32, 0.0f32);
    for w in pts.windows(3) {
        let a = [w[1].pos[0] - w[0].pos[0], w[1].pos[2] - w[0].pos[2]];
        let b = [w[2].pos[0] - w[1].pos[0], w[2].pos[2] - w[1].pos[2]];
        let (la, lb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
        if la < 0.5 || lb < 0.5 {
            continue;
        }
        let turn = (a[0] * b[1] - a[1] * b[0]) / (la * lb);
        agree += turn * w[1].steer;
        total += (turn * w[1].steer).abs();
    }
    (total > 1e-4 && agree.abs() > total * 0.3).then_some(agree < 0.0)
}

fn build(sim: Sim, f: &Frame, t: &Trace, session_id: i64) -> Lap {
    let len = f.track_length;
    let last = t.samples.last().unwrap();
    // O último trecho até a linha é extrapolado pela velocidade.
    let time = last.t + ((len - last.dist).max(0.0) / last.speed.max(5.0)).min(2.0);
    let mut lap = Lap {
        meta: LapMeta {
            id: 0,
            kind: LapKind::Own,
            sim,
            track: f.track.clone(),
            layout: f.layout.clone(),
            car: f.car.clone(),
            class: f.class.clone(),
            driver: f.driver.clone(),
            session: f.session.clone(),
            session_id,
            recorded_at: crate::now_unix(),
            lap_number: t.lap_number,
            time,
            thirds: [0.0; 3],
            valid: t.valid,
            pit: t.pit,
            track_length: len,
            fuel_used: 0.0,
            air_temp: f.air_temp,
            track_temp: f.track_temp,
        },
        samples: t.samples.clone(),
    };
    set_time(&mut lap, time);
    lap
}

fn set_time(lap: &mut Lap, time: f32) {
    let len = lap.meta.track_length;
    let at = |d: f32| {
        let i = lap
            .samples
            .partition_point(|s| s.dist < d)
            .min(lap.samples.len() - 1)
            .max(1);
        let (a, b) = (lap.samples[i - 1], lap.samples[i]);
        a.t + (b.t - a.t) * ((d - a.dist) / (b.dist - a.dist).max(0.01)).clamp(0.0, 1.0)
    };
    let (a, b) = (at(len / 3.0), at(len * 2.0 / 3.0));
    lap.meta.time = time;
    lap.meta.thirds = [a, b - a, time - b];
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::Db;

    /// Sozinho na Innovative, contra dois GT3 e um Hypercar: guarda o melhor de cada categoria.
    #[test]
    fn keeps_the_fastest_rival_of_each_class() {
        let car = |pace: f32| crate::demo::Driver::new(vec![(pace, None); 2]);
        let mut me = car(0.90);
        let mut others = [
            ("GT3", "Lento", car(0.92)),
            ("GT3", "Rápido", car(0.96)),
            ("Hypercar", "Líder", car(1.0)),
        ];
        let mut rec = Recorder::new(Sim::Lmu);
        let db = Db::memory().unwrap();
        for _ in 0..60 * 160 {
            let mut f = me.step(1.0 / 60.0);
            f.class = "Innovative".into();
            for (i, (class, driver, car)) in others.iter_mut().enumerate() {
                let r = car.step(1.0 / 60.0);
                f.rivals.push(RivalFrame {
                    id: i as i32,
                    driver: driver.to_string(),
                    car: format!("Carro {class}"),
                    class: class.to_string(),
                    lap_number: r.lap_number,
                    lap_dist: r.lap_dist,
                    lap_time: r.lap_time,
                    last_lap: r.last_lap,
                    in_pits: false,
                    speed: r.speed,
                    throttle: r.throttle,
                    brake: r.brake,
                    steer: r.steer,
                    gear: r.gear,
                    rpm: r.rpm,
                    pos: r.pos,
                });
            }
            for mut lap in rec.push(&f) {
                db.save_lap(&mut lap).unwrap();
            }
        }
        let metas = db.metas().unwrap();
        let mut rivals: Vec<_> = metas
            .iter()
            .filter(|m| m.kind == LapKind::Rival)
            .map(|m| (m.class.as_str(), m.driver.as_str(), m.car.as_str()))
            .collect();
        rivals.sort();
        assert_eq!(
            rivals,
            [("GT3", "Rápido", "Carro GT3"), ("Hypercar", "Líder", "Carro Hypercar")]
        );
        let own: Vec<_> = metas.iter().filter(|m| m.kind == LapKind::Own).collect();
        assert!(!own.is_empty() && own.iter().all(|m| m.class == "Innovative"));
    }

    /// Dirige como o LMU publica: tempo oficial 0,2 s depois da linha e -1 na volta anulada.
    #[test]
    fn lmu_decides_validity_with_the_official_time() {
        let mut me = crate::demo::Driver::new(vec![(0.95, None); 3]);
        let mut rec = Recorder::new(Sim::Lmu);
        let (mut laps, mut last, mut since) = (Vec::new(), -1.0, 0.0);
        for _ in 0..60 * 220 {
            let mut f = me.step(1.0 / 60.0);
            since = if f.lap_time < 0.2 { 0.0 } else { since + 1.0 / 60.0 };
            if since > 0.0 && f.last_lap > 0.0 {
                // A segunda volta é anulada; as outras valem.
                last = if f.lap_number == 2 { -1.0 } else { f.last_lap };
            }
            f.last_lap = last;
            // Suspensa por um instante no meio de toda volta.
            f.lap_valid = !(30.0..31.6).contains(&f.lap_time);
            laps.extend(rec.push(&f));
        }
        let valid: Vec<_> = laps.iter().map(|l| (l.meta.lap_number, l.meta.valid)).collect();
        assert_eq!(valid, [(0, true), (1, false), (2, true)]);
    }

    #[test]
    fn a_restart_opens_another_session() {
        let mut ids = Vec::new();
        let mut rec = Recorder::new(Sim::Lmu);
        for _ in 0..2 {
            let mut me = crate::demo::Driver::new(vec![(0.95, None); 3]);
            for _ in 0..60 * 80 {
                ids.extend(rec.push(&me.step(1.0 / 60.0)).iter().map(|l| l.meta.session_id));
            }
        }
        assert!(ids.len() == 2 && ids[0] != ids[1], "{ids:?}");
    }
}
