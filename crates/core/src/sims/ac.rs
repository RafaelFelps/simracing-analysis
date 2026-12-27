//! Assetto Corsa (2014): páginas `acpmf_*`, estruturas com alinhamento de 4 bytes.

use super::{Reader, kpa, mean3, mem::*};
use crate::model::*;

pub struct Ac {
    phys: Mapping,
    graph: Mapping,
    stat: Mapping,
    last_packet: i32,
}

impl Ac {
    pub fn open() -> Option<Self> {
        let stat = Mapping::open("Local\\acpmf_static", 688)?;
        // O Competizione usa os mesmos nomes com outro layout (versão 1.8 em diante).
        if !is_ac1(&stat.read(30).wstr(0, 15)) {
            return None;
        }
        Some(Ac {
            phys: Mapping::open("Local\\acpmf_physics", 580)?,
            graph: Mapping::open("Local\\acpmf_graphics", 296)?,
            stat,
            last_packet: -1,
        })
    }
}

fn is_ac1(version: &str) -> bool {
    let mut it = version.split('.').map(|x| x.parse::<u32>().unwrap_or(0));
    it.next() == Some(1) && it.next().is_some_and(|m| m < 8)
}

impl Reader for Ac {
    fn poll(&mut self) -> Option<Frame> {
        let p = self.phys.read(580);
        if p.i32(0) == self.last_packet {
            return None;
        }
        self.last_packet = p.i32(0);
        Some(parse(&p, &self.graph.read(296), &self.stat.read(688)))
    }
}

fn parse(p: &Page, g: &Page, s: &Page) -> Frame {
    let len = s.f32(520);
    let session = match g.i32(8) {
        0 => "Treino",
        1 => "Classificação",
        2 => "Corrida",
        3 => "Hotlap",
        4 => "Time Attack",
        5 => "Drift",
        6 => "Drag",
        _ => "Sessão",
    };
    Frame {
        track: s.wstr(134, 33),
        layout: s.wstr(524, 33),
        car: s.wstr(68, 33),
        class: String::new(),
        driver: format!("{} {}", s.wstr(200, 33), s.wstr(266, 33)).trim().to_string(),
        session: session.into(),
        track_length: len,
        live: g.i32(4) == 2,
        lap_number: g.i32(132),
        lap_dist: g.f32(248) * len,
        lap_time: g.i32(140) as f32 / 1000.0,
        last_lap: g.i32(144) as f32 / 1000.0,
        // O jogo não publica a validade; o padrão dele é anular com 3+ rodas fora.
        lap_valid: p.i32(244) < 3,
        in_pits: g.i32(160) != 0 || g.i32(276) != 0,
        place: g.i32(136),
        speed: p.f32(28) / 3.6,
        throttle: p.f32(4),
        brake: p.f32(8),
        steer: p.f32(24).clamp(-1.0, 1.0),
        steer_range: 0.0,
        gear: p.i32(16) - 1,
        rpm: p.i32(20) as f32,
        max_rpm: s.i32(412) as f32,
        fuel: p.f32(12),
        pos: g.f32x(252),
        lat_g: p.f32(44),
        long_g: p.f32(52),
        // `abs`/`tc` aqui são a intensidade ajustada, não a atuação.
        abs: false,
        tc: false,
        tyre_temp: mean3(p.f32x(368), p.f32x(384), p.f32x(400)),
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
    fn tells_ac_from_acc() {
        assert!(is_ac1("1.7"));
        assert!(!is_ac1("1.9"));
        assert!(!is_ac1(""));
    }

    #[test]
    fn parses_units() {
        let (mut p, mut g, mut s) = (vec![0u8; 580], vec![0u8; 296], vec![0u8; 688]);
        p[28..32].copy_from_slice(&180f32.to_le_bytes());
        p[16..20].copy_from_slice(&4i32.to_le_bytes());
        g[4..8].copy_from_slice(&2i32.to_le_bytes());
        g[140..144].copy_from_slice(&103_398i32.to_le_bytes());
        g[248..252].copy_from_slice(&0.5f32.to_le_bytes());
        s[520..524].copy_from_slice(&4900f32.to_le_bytes());
        for (i, c) in "imola".encode_utf16().enumerate() {
            s[134 + i * 2..136 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        let f = parse(&Page(p), &Page(g), &Page(s));
        assert_eq!((f.speed, f.gear, f.live, f.lap_dist), (50.0, 3, true, 2450.0));
        assert_eq!((f.track.as_str(), f.lap_time), ("imola", 103.398));
    }
}
