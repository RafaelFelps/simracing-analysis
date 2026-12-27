//! Pista e piloto sintéticos: servem para experimentar o app sem jogo aberto e para
//! testar o caminho completo (frames -> gravador -> análise).

use crate::model::*;
use crate::recorder::Recorder;
use crate::sims::Reader;
use std::f32::consts::TAU;
use std::time::Instant;

const STEP: f32 = 2.0;

struct Track {
    pos: Vec<[f32; 3]>,
    curv: Vec<f32>,
    len: f32,
}

fn track() -> Track {
    let at = |a: f32| {
        let r = 480.0 * (1.0 + 0.24 * (2.0 * a + 0.6).cos() + 0.16 * (3.0 * a + 1.9).cos() + 0.075 * (7.0 * a).cos());
        [r * a.cos(), 9.0 * (2.0 * a).sin(), r * a.sin()]
    };
    let fine: Vec<[f32; 3]> = (0..=40_000).map(|i| at(i as f32 / 40_000.0 * TAU)).collect();
    let mut pos = vec![fine[0]];
    let mut acc = 0.0;
    for w in fine.windows(2) {
        acc += (w[1][0] - w[0][0]).hypot(w[1][2] - w[0][2]);
        if acc >= STEP {
            acc -= STEP;
            pos.push(w[1]);
        }
    }
    let n = pos.len();
    let k = 4;
    let curv = (0..n)
        .map(|i| {
            let (a, b, c) = (pos[(i + n - k) % n], pos[i], pos[(i + k) % n]);
            let (u, v) = ([b[0] - a[0], b[2] - a[2]], [c[0] - b[0], c[2] - b[2]]);
            (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]) / (k as f32 * STEP)
        })
        .collect();
    Track {
        len: n as f32 * STEP,
        pos,
        curv,
    }
}

/// Perfil de uma volta: velocidade e pedais por ponto da pista. `skill` 1 = limite;
/// `mistake` = trecho (fração da pista) em que o piloto perde aderência.
fn profile(t: &Track, skill: f32, mistake: Option<f32>) -> Vec<(f32, f32, f32)> {
    let n = t.pos.len();
    let grip = |i: usize| {
        let x = i as f32 / n as f32;
        let wobble = 1.0 - (1.0 - skill) * (1.0 + (x * 31.0).sin());
        let slip = mistake.map_or(0.0, |m| if (x - m).abs() < 0.03 { 0.2 } else { 0.0 });
        (wobble - slip).max(0.5)
    };
    let mut v: Vec<f32> = (0..n)
        .map(|i| (17.0 * grip(i) / t.curv[i].abs().max(1e-4)).sqrt().min(78.0))
        .collect();
    // Duas passagens para a volta emendar na linha de chegada.
    for i in (0..2 * n).rev() {
        let (a, b) = (i % n, (i + 1) % n);
        v[a] = v[a].min((v[b] * v[b] + 2.0 * 15.0 * skill.powi(3) * STEP).sqrt());
    }
    for i in 0..2 * n {
        let (a, b) = (i % n, (i + 1) % n);
        let acc = 11.0 * (1.0 - v[a] / 92.0);
        v[b] = v[b].min((v[a] * v[a] + 2.0 * acc * STEP).sqrt());
    }
    (0..n)
        .map(|i| {
            let acc = (v[(i + 1) % n].powi(2) - v[i].powi(2)) / (2.0 * STEP);
            let max = 11.0 * (1.0 - v[i] / 92.0);
            let throttle = if acc > -0.8 {
                ((acc + 0.8) / (max + 0.8)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let brake = if acc < -1.5 { (-acc / 15.0).min(1.0) } else { 0.0 };
            (v[i], throttle, brake)
        })
        .collect()
}

pub struct Driver {
    track: Track,
    prof: Vec<(f32, f32, f32)>,
    laps: Vec<(f32, Option<f32>)>,
    dist: f32,
    t: f32,
    lap: i32,
    last: f32,
    fuel: f32,
}

impl Driver {
    pub(crate) fn new(laps: Vec<(f32, Option<f32>)>) -> Self {
        let track = track();
        let prof = profile(&track, laps[0].0, laps[0].1);
        Driver {
            track,
            prof,
            laps,
            dist: 0.0,
            t: 0.0,
            lap: 0,
            last: 0.0,
            fuel: 60.0,
        }
    }

    pub(crate) fn step(&mut self, dt: f32) -> Frame {
        let v = self.prof[(self.dist / STEP) as usize % self.prof.len()].0;
        self.dist += v * dt;
        self.t += dt;
        self.fuel = (self.fuel - 0.022 * dt).max(5.0);
        if self.dist >= self.track.len {
            self.dist -= self.track.len;
            let over = self.dist / v;
            self.last = self.t - over;
            self.t = over;
            self.lap += 1;
            let (skill, mistake) = self.laps[self.lap as usize % self.laps.len()];
            self.prof = profile(&self.track, skill, mistake);
        }
        let i = (self.dist / STEP) as usize % self.prof.len();
        let (v, throttle, brake) = self.prof[i];
        let curv = self.track.curv[i];
        let gear = ((v / 13.0) as i32 + 1).clamp(1, 6);
        let lat = v * v * curv / 9.81;
        let heat = std::array::from_fn(|w| 82.0 + lat.abs() * 5.0 + w as f32 * 1.5);
        Frame {
            track: "Autódromo Demo".into(),
            car: "Protótipo Demo".into(),
            class: "Demo".into(),
            driver: "Piloto Demo".into(),
            session: "Treino".into(),
            track_length: self.track.len,
            live: true,
            lap_number: self.lap,
            lap_dist: self.dist,
            lap_time: self.t,
            last_lap: self.last,
            lap_valid: true,
            place: 1,
            speed: v,
            throttle,
            brake,
            steer: (curv * 25.0).clamp(-1.0, 1.0),
            gear,
            rpm: 4000.0 + (v / 13.0).fract() * 4200.0,
            max_rpm: 8600.0,
            fuel: self.fuel,
            pos: self.track.pos[i],
            lat_g: lat,
            long_g: (throttle * 11.0 * (1.0 - v / 92.0) - brake * 15.0) / 9.81,
            abs: brake > 0.97,
            tyre_temp: heat,
            tyre_press: [172.0, 174.0, 168.0, 170.0],
            brake_temp: [380.0 + brake * 200.0; 4],
            air_temp: 24.0,
            track_temp: 33.0,
            ..Default::default()
        }
    }
}

const PRACTICE: [(f32, Option<f32>); 8] = [
    (0.90, Some(0.42)),
    (0.92, None),
    (0.925, Some(0.75)),
    (0.94, None),
    (0.935, Some(0.2)),
    (0.95, None),
    (0.955, Some(0.6)),
    (0.96, None),
];

/// Sessão completa simulada, mais uma volta de referência no limite.
pub fn session() -> Vec<Lap> {
    let run = |laps: Vec<(f32, Option<f32>)>| {
        let n = laps.len();
        let mut d = Driver::new(laps);
        let mut rec = Recorder::new(Sim::Demo);
        let mut out = Vec::new();
        while out.len() < n {
            out.extend(rec.push(&d.step(1.0 / 60.0)));
        }
        out
    };
    let mut laps = run(PRACTICE.to_vec());
    let mut reference = run(vec![(1.0, None)]);
    for l in &mut reference {
        l.meta.kind = LapKind::Imported;
        l.meta.driver = "Referência Demo".into();
    }
    laps.extend(reference);
    laps
}

/// Reproduz a demonstração em tempo real, para ver o painel e o overlay.
pub struct DemoReader {
    driver: Driver,
    last: Instant,
}

impl DemoReader {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        DemoReader {
            driver: Driver::new(PRACTICE.to_vec()),
            last: Instant::now(),
        }
    }
}

impl Reader for DemoReader {
    fn poll(&mut self) -> Option<Frame> {
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        Some(self.driver.step(dt))
    }
}
