//! Le Mans Ultimate: bloco oficial `LMU_Data`.
//!
//! O layout é o declarado em `Support/SharedMemoryInterface` dentro da instalação do
//! jogo. O header é proprietário e não é redistribuído aqui; os offsets abaixo foram
//! obtidos compilando-o com `offsetof` (ver docs/telemetria.md).

use super::{Reader, mem::*};
use crate::model::*;
use std::collections::HashMap;

const SIZE: usize = 324_824;
const SCORING: usize = 1632;
const VEH: usize = SCORING + 560;
const VEH_SIZE: usize = 584;
const TELEMETRY: usize = 128_464;
const TELEM: usize = TELEMETRY + 4;
const TELEM_SIZE: usize = 1888;
const WHEEL: usize = 848;
const WHEEL_SIZE: usize = 260;
const MAX_CARS: usize = 104;
const PACE_CAR: u8 = 8;
const G: f32 = 9.81;

/// `mLapDist` só atualiza a ~5 Hz; entre atualizações integra a velocidade.
#[derive(Default)]
struct DistTracker {
    raw: f32,
    dist: f32,
    at: f64,
}

impl DistTracker {
    fn update(&mut self, raw: f32, speed: f32, at: f64) -> f32 {
        let dt = (at - self.at).clamp(0.0, 0.5) as f32;
        self.at = at;
        if raw != self.raw {
            self.raw = raw;
            self.dist = raw;
        } else {
            self.dist += speed * dt;
        }
        self.dist
    }
}

pub struct Lmu {
    map: Mapping,
    dists: HashMap<i32, DistTracker>,
    last_et: f64,
}

impl Lmu {
    pub fn open() -> Option<Self> {
        Some(Lmu {
            map: Mapping::open("LMU_Data", SIZE)?,
            dists: HashMap::new(),
            last_et: 0.0,
        })
    }

    /// Copia o bloco sem usar a trava do jogo (que exigiria escrita); se o relógio do
    /// jogador mudou durante a cópia, tenta de novo.
    fn snapshot(&self) -> Option<Page> {
        for _ in 0..4 {
            let p = self.map.read(SIZE);
            let at = TELEM + p.u8(TELEMETRY + 1) as usize * TELEM_SIZE + 12;
            if self.map.read(at + 8).u64(at) == p.u64(at) {
                return Some(p);
            }
        }
        None
    }
}

impl Reader for Lmu {
    fn poll(&mut self) -> Option<Frame> {
        let p = self.snapshot()?;
        let idx = p.u8(TELEMETRY + 1) as usize;
        if !p.bool(TELEMETRY + 2) || idx >= MAX_CARS {
            return None;
        }
        let et = p.raw_f64(TELEM + idx * TELEM_SIZE + 12);
        if et == self.last_et || !et.is_finite() {
            return None;
        }
        self.last_et = et;
        parse(&p, &mut self.dists)
    }
}

fn session_name(n: i32) -> &'static str {
    match n {
        0 => "Teste",
        1..=4 => "Treino",
        5..=8 => "Classificação",
        9 => "Warmup",
        10..=13 => "Corrida",
        _ => "Sessão",
    }
}

/// O jogo corta o modelo em 29 letras; completa os que se conhece.
fn full_name(model: String) -> String {
    match model.as_str() {
        "Aston Martin Vantage AMR LMGT" => model + "3",
        "Chevrolet Corvette Z06 LMGT3." => model + "R",
        _ => model,
    }
}

/// Categoria do carro, na ordem de `IP_VehicleClass` do header do jogo. Um código novo,
/// de uma atualização futura, cai no texto que o próprio jogo mostra.
fn class_name(code: u8, text: String) -> String {
    match code {
        0 if !text.is_empty() => "Hypercar",
        2 => "LMP2 ELMS",
        3 => "LMP2",
        4 => "LMP3",
        5 => "GTE",
        6 => "GT3",
        7 => "Innovative",
        PACE_CAR => "Safety car",
        _ => return text,
    }
    .into()
}

fn parse(p: &Page, dists: &mut HashMap<i32, DistTracker>) -> Option<Frame> {
    let telem: HashMap<i32, usize> = (0..(p.u8(TELEMETRY) as usize).min(MAX_CARS))
        .map(|i| TELEM + i * TELEM_SIZE)
        .map(|o| (p.i32(o), o))
        .collect();
    let mut frame = None;
    let mut rivals = Vec::new();
    for i in 0..(p.i32(SCORING + 104).max(0) as usize).min(MAX_CARS) {
        let v = VEH + i * VEH_SIZE;
        let id = p.i32(v);
        let Some(&t) = telem.get(&id) else { continue };
        let et = p.raw_f64(t + 12);
        let vel = p.f64x3(t + 184);
        let speed = vel.iter().map(|x| x * x).sum::<f32>().sqrt();
        let lap_dist = dists.entry(id).or_default().update(p.f64(v + 104), speed, et);
        let r = RivalFrame {
            id,
            driver: p.str(v + 4, 32),
            car: Some(full_name(p.str(t + 796, 30)))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| p.str(v + 36, 64)),
            class: class_name(p.u8(t + 826), p.str(v + 200, 32)),
            lap_number: p.i32(t + 20),
            lap_dist,
            lap_time: (et - p.raw_f64(t + 24)) as f32,
            last_lap: p.f64(v + 168),
            in_pits: p.bool(v + 198),
            speed,
            throttle: p.f64(t + 388),
            brake: p.f64(t + 396),
            steer: p.f64(t + 404),
            gear: p.i32(t + 352),
            rpm: p.f64(t + 356),
            pos: p.f64x3(t + 160),
        };
        if !p.bool(v + 196) {
            if p.u8(t + 826) != PACE_CAR {
                rivals.push(r);
            }
            continue;
        }
        let acc = p.f64x3(t + 208);
        let wheel = |i: usize, off: usize| p.f64(t + WHEEL + i * WHEEL_SIZE + off);
        frame = Some(Frame {
            track: p.str(SCORING, 64),
            layout: String::new(),
            track_length: p.f64(SCORING + 88),
            session: session_name(p.i32(SCORING + 64)).into(),
            // Controle 0 = jogador local; fase 9 = pausado.
            live: p.bool(SCORING + 115) && p.u8(v + 197) == 0 && p.u8(SCORING + 108) != 9,
            // 2 = conta volta e tempo. Cai para 1 enquanto o jogo analisa uma saída de pista e
            // volta a 2 se ele perdoa; a palavra final é o tempo oficial, ver `Recorder`.
            lap_valid: !p.bool(t + 745) && p.u8(v + 506) == 2,
            place: p.u8(v + 199) as i32,
            max_rpm: p.f64(t + 532),
            fuel: p.f64(t + 524),
            lat_g: -acc[0] / G,
            long_g: -acc[2] / G,
            abs: p.bool(t + 746),
            tc: p.bool(t + 747),
            tyre_temp: std::array::from_fn(|i| (0..3).map(|k| wheel(i, 128 + k * 8)).sum::<f32>() / 3.0 - 273.15),
            tyre_press: std::array::from_fn(|i| wheel(i, 120)),
            brake_temp: std::array::from_fn(|i| wheel(i, 24)),
            air_temp: p.f64(SCORING + 228),
            track_temp: p.f64(SCORING + 236),
            car: r.car,
            class: r.class,
            driver: r.driver,
            lap_number: r.lap_number,
            lap_dist: r.lap_dist,
            lap_time: r.lap_time,
            last_lap: r.last_lap,
            in_pits: r.in_pits,
            speed: r.speed,
            throttle: r.throttle,
            brake: r.brake,
            steer: r.steer,
            steer_range: p.f32(t + 692),
            gear: r.gear,
            rpm: r.rpm,
            pos: r.pos,
            rivals: Vec::new(),
        });
    }
    frame.map(|f| Frame { rivals, ..f })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(b: &mut [u8], off: usize, v: &[u8]) {
        b[off..off + v.len()].copy_from_slice(v);
    }

    #[test]
    fn completes_names_cut_by_the_game() {
        let name = |s: &str| full_name(s.into());
        assert_eq!(name("Aston Martin Vantage AMR LMGT"), "Aston Martin Vantage AMR LMGT3");
        assert_eq!(name("Chevrolet Corvette Z06 LMGT3."), "Chevrolet Corvette Z06 LMGT3.R");
        assert_eq!(name("BMW M4 LMGT3"), "BMW M4 LMGT3");
    }

    #[test]
    fn names_every_class() {
        let name = |code, text: &str| class_name(code, text.into());
        assert_eq!(name(0, "Hyper"), "Hypercar");
        assert_eq!(name(7, "Innovative"), "Innovative");
        assert_eq!((name(2, "x"), name(3, "x")), ("LMP2 ELMS".into(), "LMP2".into()));
        assert_eq!(
            (name(4, "x"), name(5, "x"), name(6, "x")),
            ("LMP3".into(), "GTE".into(), "GT3".into())
        );
        // Categoria que o app ainda não conhece, ou jogo que não preencheu o campo.
        assert_eq!(
            (name(9, "Nova"), name(255, "GT3"), name(0, "")),
            ("Nova".into(), "GT3".into(), String::new())
        );
    }

    #[test]
    fn reads_player_and_rival() {
        let mut b = vec![0u8; SIZE];
        put(&mut b, TELEMETRY, &[2, 1, 1]);
        put(&mut b, SCORING, b"Interlagos");
        put(&mut b, SCORING + 88, &4309.0f64.to_le_bytes());
        put(&mut b, SCORING + 104, &2i32.to_le_bytes());
        b[SCORING + 115] = 1;
        for (i, id) in [7i32, 9].into_iter().enumerate() {
            let (v, t) = (VEH + i * VEH_SIZE, TELEM + i * TELEM_SIZE);
            put(&mut b, v, &id.to_le_bytes());
            put(&mut b, t, &id.to_le_bytes());
            put(&mut b, v + 4, if id == 9 { b"Eu".as_slice() } else { b"Rival" });
            put(&mut b, v + 104, &1000.0f64.to_le_bytes());
            put(&mut b, t + 12, &100.0f64.to_le_bytes());
            put(&mut b, t + 24, &70.0f64.to_le_bytes());
            put(&mut b, t + 184 + 16, &(-50.0f64).to_le_bytes());
            b[v + 196] = (id == 9) as u8;
        }
        let mut d = HashMap::new();
        let f = parse(&Page(b.clone()), &mut d).unwrap();
        assert_eq!(
            (f.track.as_str(), f.driver.as_str(), f.live),
            ("Interlagos", "Eu", true)
        );
        assert_eq!((f.lap_time, f.speed, f.lap_dist), (30.0, 50.0, 1000.0));
        assert_eq!(f.rivals.len(), 1);
        assert_eq!(f.rivals[0].driver, "Rival");
        // Sem nova pontuação, a distância avança pela velocidade.
        put(&mut b, TELEM + TELEM_SIZE + 12, &100.1f64.to_le_bytes());
        let f = parse(&Page(b), &mut d).unwrap();
        assert!((f.lap_dist - 1005.0).abs() < 0.01);
    }

    /// Dirige a demonstração através do formato do LMU: distância a 5 Hz e eixo z invertido.
    #[test]
    fn records_laps_through_the_real_layout() {
        let mut car = crate::demo::Driver::new(vec![(0.95, None), (0.98, None)]);
        let mut rec = crate::recorder::Recorder::new(Sim::Lmu);
        let mut b = vec![0u8; SIZE];
        let (v, t) = (VEH, TELEM);
        put(&mut b, TELEMETRY, &[1, 0, 1]);
        put(&mut b, SCORING, b"Teste");
        put(&mut b, SCORING + 104, &1i32.to_le_bytes());
        b[SCORING + 115] = 1;
        b[v + 196] = 1;
        let (mut laps, mut expected, mut dists, mut et) = (Vec::new(), Vec::new(), HashMap::new(), 0.0f64);
        for tick in 0..60 * 220 {
            let f = car.step(1.0 / 60.0);
            et += 1.0 / 60.0;
            if expected.last() != Some(&f.last_lap) && f.last_lap > 0.0 {
                expected.push(f.last_lap);
            }
            let mut d = |off: usize, x: f32| put(&mut b, off, &(x as f64).to_le_bytes());
            d(SCORING + 88, f.track_length);
            if tick % 12 == 0 {
                d(v + 104, f.lap_dist);
                d(v + 168, f.last_lap);
            }
            d(t + 184 + 16, -f.speed);
            d(t + 388, f.throttle);
            d(t + 396, f.brake);
            d(t + 404, f.steer);
            d(t + 160, f.pos[0]);
            d(t + 176, -f.pos[2]);
            put(&mut b, t + 12, &et.to_le_bytes());
            put(&mut b, t + 24, &(et - f.lap_time as f64).to_le_bytes());
            put(&mut b, t + 20, &f.lap_number.to_le_bytes());
            laps.extend(rec.push(&parse(&Page(b.clone()), &mut dists).unwrap()));
        }
        assert_eq!(laps.len(), 3, "esperado: {expected:?}");
        for (l, e) in laps.iter().zip(&expected) {
            assert!((l.meta.time - e).abs() < 0.002, "{} x {e}", l.meta.time);
            // Espelhamento desfeito: o traçado volta ao sentido original.
            assert_eq!(crate::recorder::needs_mirror(&l.samples), Some(false));
        }
    }
}
