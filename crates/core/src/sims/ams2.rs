//! Automobilista 2: bloco `$pcars2$` (herdado do Project CARS 2). É preciso ligar
//! Opções > Sistema > Memória compartilhada = "Project CARS 2".

use super::{Reader, mem::*};
use crate::model::*;
use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::Instant;

const N: usize = 64;
const PART: usize = 28;
const PART_SIZE: usize = 100;

/// (nome, tamanho do elemento, quantidade); números alinham em 4 bytes, texto e bool em 1.
/// A ordem é a do bloco. Só ela determina os offsets.
#[rustfmt::skip]
const FIELDS: &[(&str, usize, usize)] = &[
    ("uthrottle", 4, 1), ("ubrake", 4, 1), ("usteer", 4, 1), ("uclutch", 4, 1),
    ("car", 1, 64), ("class", 1, 64), ("laps_in_event", 4, 1),
    ("track", 1, 64), ("layout", 1, 64), ("track_length", 4, 1),
    ("num_sectors", 4, 1), ("invalid", 1, 1), ("best_lap", 4, 1), ("last_lap", 4, 1),
    ("current_time", 4, 1), ("splits_and_sectors", 4, 18),
    ("flag", 4, 2), ("pit_mode", 4, 1), ("pit_schedule", 4, 1), ("car_flags", 4, 1),
    ("fluids", 4, 5), ("fuel_level", 4, 1), ("fuel_capacity", 4, 1),
    ("speed", 4, 1), ("rpm", 4, 1), ("max_rpm", 4, 1),
    ("brake", 4, 1), ("throttle", 4, 1), ("clutch", 4, 1), ("steering", 4, 1),
    ("gear", 4, 1), ("num_gears", 4, 1), ("odometer", 4, 1), ("abs_active", 1, 1),
    ("collision", 4, 2), ("boost_active", 1, 1), ("boost", 4, 1),
    ("orientation", 4, 3), ("local_vel", 4, 3), ("world_vel", 4, 3), ("ang_vel", 4, 3),
    ("local_acc", 4, 3), ("world_acc", 4, 3), ("extents", 4, 3),
    ("tyre_flags_to_slip", 4, 20), ("tyre_temp", 4, 4), ("tyre_grip_to_susp_damage", 4, 24),
    ("brake_temp", 4, 4), ("tyre_layers", 4, 20),
    ("crash_aero_engine", 4, 3), ("air_temp", 4, 1), ("track_temp", 4, 1), ("weather", 4, 5),
    ("sequence", 4, 1), ("wheel_susp", 4, 12), ("air_pressure", 4, 4),
    ("engine_wings_handbrake", 4, 5), ("sector_times", 4, N * 6), ("fastest_laps", 4, N),
    ("last_laps", 4, N), ("laps_invalid", 1, N), ("race_states", 4, N), ("pit_modes", 4, N),
    ("orientations", 4, N * 3), ("speeds", 4, N), ("car_names", 64, N), ("car_classes", 64, N),
];

struct Layout {
    at: HashMap<&'static str, usize>,
    size: usize,
}

fn layout() -> &'static Layout {
    static L: OnceLock<Layout> = OnceLock::new();
    L.get_or_init(|| {
        let mut off = PART + N * PART_SIZE;
        let mut at = HashMap::new();
        for &(name, size, count) in FIELDS {
            if size == 4 {
                off = off.next_multiple_of(4);
            }
            at.insert(name, off);
            off += size * count;
        }
        Layout { at, size: off }
    })
}

pub struct Ams2 {
    map: Mapping,
    last_seq: u32,
    /// O jogo não informa o tempo da volta dos outros carros: cronometra aqui.
    clocks: HashMap<i32, (i32, f32)>,
    last_poll: Instant,
}

impl Ams2 {
    pub fn open() -> Option<Self> {
        let map = Mapping::open("$pcars2$", layout().size)?;
        Some(Ams2 {
            map,
            last_seq: 0,
            clocks: HashMap::new(),
            last_poll: Instant::now(),
        })
    }
}

impl Reader for Ams2 {
    fn poll(&mut self) -> Option<Frame> {
        let l = layout();
        let seq_at = l.at["sequence"];
        let p = self.map.read(l.size);
        let seq = p.u32(seq_at);
        // Contador ímpar = jogo no meio da escrita.
        if seq == self.last_seq || seq % 2 == 1 || self.map.read(seq_at + 4).u32(seq_at) != seq {
            return None;
        }
        self.last_seq = seq;
        let dt = self.last_poll.elapsed().as_secs_f32().min(0.2);
        self.last_poll = Instant::now();
        parse(&p, &mut self.clocks, dt)
    }
}

fn parse(p: &Page, clocks: &mut HashMap<i32, (i32, f32)>, dt: f32) -> Option<Frame> {
    let o = |n: &str| layout().at[n];
    let f = |n: &str| p.f32(o(n));
    let me = p.i32(20);
    if !(0..N as i32).contains(&me) || !(9..100).contains(&p.u32(0)) {
        return None;
    }
    let live = p.u32(8) == 2;
    let part = |i: usize| PART + i * PART_SIZE;
    let mut rivals = Vec::new();
    for i in 0..(p.i32(24).max(0) as usize).min(N) {
        let b = part(i);
        if i as i32 == me || !p.bool(b) {
            continue;
        }
        let lap = p.i32(b + 92);
        let clock = clocks.entry(i as i32).or_insert((lap, 0.0));
        if clock.0 != lap {
            *clock = (lap, 0.0);
        } else if live {
            clock.1 += dt;
        }
        rivals.push(RivalFrame {
            id: i as i32,
            driver: p.str(b + 1, 64),
            car: p.str(o("car_names") + i * 64, 64),
            class: p.str(o("car_classes") + i * 64, 64),
            lap_number: lap,
            lap_dist: p.f32(b + 80),
            lap_time: clock.1,
            last_lap: p.f32(o("last_laps") + i * 4),
            in_pits: p.u32(o("pit_modes") + i * 4) != 0,
            speed: p.f32(o("speeds") + i * 4),
            pos: p.f32x(b + 68),
            ..Default::default()
        });
    }
    let b = part(me as usize);
    let acc: [f32; 3] = p.f32x(o("local_acc"));
    let session = match p.u32(12) {
        1 => "Treino",
        2 => "Teste",
        3 => "Classificação",
        4 => "Formação",
        5 => "Corrida",
        6 => "Time Attack",
        _ => "Sessão",
    };
    Some(Frame {
        track: p.str(o("track"), 64),
        layout: p.str(o("layout"), 64),
        car: p.str(o("car"), 64),
        class: p.str(o("class"), 64),
        driver: p.str(b + 1, 64),
        session: session.into(),
        track_length: f("track_length"),
        live,
        lap_number: p.i32(b + 92),
        lap_dist: p.f32(b + 80),
        lap_time: f("current_time").max(0.0),
        last_lap: f("last_lap").max(0.0),
        lap_valid: !p.bool(o("invalid")),
        in_pits: p.u32(o("pit_mode")) != 0,
        place: p.i32(b + 84),
        speed: f("speed"),
        throttle: f("uthrottle"),
        brake: f("ubrake"),
        steer: f("usteer").clamp(-1.0, 1.0),
        steer_range: 0.0,
        gear: p.i32(o("gear")),
        rpm: f("rpm"),
        max_rpm: f("max_rpm"),
        fuel: f("fuel_level") * f("fuel_capacity"),
        pos: p.f32x(b + 68),
        lat_g: acc[0] / 9.81,
        long_g: acc[2] / 9.81,
        abs: p.bool(o("abs_active")),
        tc: false,
        tyre_temp: p.f32x(o("tyre_temp")),
        tyre_press: p.f32x(o("air_pressure")),
        brake_temp: p.f32x(o("brake_temp")),
        air_temp: f("air_temp"),
        track_temp: f("track_temp"),
        rivals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[rustfmt::skip]
    fn known_offsets() {
        let l = layout();
        // Conferidos contra outra transcrição do `SharedMemory.h` (versão 14).
        for (name, off) in [
            ("uthrottle", 6428), ("car", 6444), ("track", 6576), ("track_length", 6704),
            ("invalid", 6712), ("current_time", 6724), ("pit_mode", 6808), ("speed", 6848),
            ("gear", 6876), ("abs_active", 6888), ("local_acc", 6956), ("tyre_temp", 7072),
            ("brake_temp", 7184), ("air_temp", 7292), ("sequence", 7320), ("air_pressure", 7372),
            ("last_laps", 9200), ("pit_modes", 9776), ("speeds", 10800), ("car_names", 11056),
            ("car_classes", 15152),
        ] {
            assert_eq!(l.at[name], off, "{name}");
        }
        assert!(l.at.values().all(|o| *o < l.size));
    }
}
