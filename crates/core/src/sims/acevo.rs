//! Assetto Corsa EVO: páginas `acevo_pmf_*`. Layout documentado pela Kunos; offsets
//! calculados pelo compilador C++ (ver docs/telemetria.md). O jogo está em acesso
//! antecipado, então uma atualização pode mudar as páginas.

use super::{Reader, kpa, mem::*};
use crate::model::*;

pub struct AcEvo {
    phys: Mapping,
    graph: Mapping,
    stat: Mapping,
    last_packet: i32,
    laps: LapCounter,
}

/// O significado de `total_lap_count` varia por sessão; o cronômetro zerando não.
#[derive(Default)]
struct LapCounter {
    n: i32,
    prev: f32,
}

impl LapCounter {
    fn update(&mut self, t: f32) -> i32 {
        if t + 5.0 < self.prev {
            self.n += 1;
        }
        self.prev = t;
        self.n
    }
}

impl AcEvo {
    pub fn open() -> Option<Self> {
        Some(AcEvo {
            phys: Mapping::open("Local\\acevo_pmf_physics", 800)?,
            graph: Mapping::open("Local\\acevo_pmf_graphics", 3936)?,
            stat: Mapping::open("Local\\acevo_pmf_static", 208)?,
            last_packet: -1,
            laps: LapCounter::default(),
        })
    }
}

impl Reader for AcEvo {
    fn poll(&mut self) -> Option<Frame> {
        let p = self.phys.read(800);
        if p.i32(0) == self.last_packet {
            return None;
        }
        self.last_packet = p.i32(0);
        let mut f = parse(&p, &self.graph.read(3936), &self.stat.read(208));
        if f.live {
            f.lap_number = self.laps.update(f.lap_time);
        }
        Some(f)
    }
}

fn parse(p: &Page, g: &Page, s: &Page) -> Frame {
    let len = match s.f32(204) {
        l if l > 100.0 => l,
        _ => g.f32(2560) * 1000.0,
    };
    let session = match s.i32(32) {
        0 => "Time Attack",
        1 => "Corrida",
        2 => "Hot Stint",
        3 => "Passeio",
        _ => "Sessão",
    };
    // Média dos quatro pontos de contato: é sempre o carro do jogador.
    let contact: [f32; 12] = p.f32x(420);
    let pos = std::array::from_fn(|k| (0..4).map(|w| contact[w * 3 + k]).sum::<f32>() / 4.0);
    Frame {
        track: s.str(136, 33),
        layout: s.str(169, 33),
        car: g.str(3086, 33),
        class: String::new(),
        driver: format!("{} {}", g.str(3020, 33), g.str(3053, 33)).trim().to_string(),
        session: session.into(),
        track_length: len,
        live: g.i32(4) == 2,
        lap_number: 0,
        lap_dist: g.f32(1244) * len,
        lap_time: g.i32(188).max(0) as f32 / 1000.0,
        last_lap: g.i32(2396).max(0) as f32 / 1000.0,
        lap_valid: g.bool(3121),
        in_pits: g.bool(3119) || g.bool(3120),
        place: g.i32(2388),
        speed: p.f32(28) / 3.6,
        throttle: p.f32(4),
        brake: p.f32(8),
        // Graus reais do volante: `steering_percent` passa de 1 em alguns carros.
        steer: (g.i32(156) as f32 / 540.0).clamp(-1.0, 1.0),
        steer_range: 1080.0,
        gear: p.i32(16) - 1,
        rpm: p.i32(20) as f32,
        max_rpm: p.i32(588) as f32,
        fuel: g.f32(196),
        pos,
        lat_g: p.f32(44),
        long_g: p.f32(52),
        abs: p.i32(676) != 0,
        tc: p.i32(672) != 0,
        // As faixas interna/média/externa (368..415) vêm zeradas na 0.10.2; esta não.
        tyre_temp: p.f32x(152),
        tyre_press: kpa(p.f32x(88)),
        brake_temp: p.f32x(348),
        air_temp: p.f32(288),
        track_temp: p.f32(292),
        rivals: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_laps_from_timer_reset() {
        let mut c = LapCounter::default();
        assert_eq!(
            [1.0, 50.0, 90.0, 0.1, 40.0, 39.9].map(|t| c.update(t)),
            [0, 0, 0, 1, 1, 1]
        );
    }

    #[test]
    fn parses_player() {
        let (mut p, mut g, mut s) = (vec![0u8; 800], vec![0u8; 3936], vec![0u8; 208]);
        for w in 0..4 {
            p[420 + w * 12..424 + w * 12].copy_from_slice(&(10.0 + w as f32).to_le_bytes());
        }
        g[1244..1248].copy_from_slice(&0.25f32.to_le_bytes());
        g[3121] = 1;
        g[3086..3091].copy_from_slice(b"m4gt3");
        g[156..160].copy_from_slice(&(-270i32).to_le_bytes());
        p[152..156].copy_from_slice(&43.5f32.to_le_bytes());
        s[204..208].copy_from_slice(&4000f32.to_le_bytes());
        let f = parse(&Page(p), &Page(g), &Page(s));
        assert_eq!(
            (f.lap_dist, f.pos[0], f.lap_valid, f.car.as_str()),
            (1000.0, 11.5, true, "m4gt3")
        );
        assert_eq!((f.steer, f.tyre_temp[0]), (-0.5, 43.5));
    }
}
