//! Guias de pista prontos, para estudar antes da primeira volta. O texto fica em `data/`.

use crate::model::Sim;
use std::sync::OnceLock;

pub struct TrackGuide {
    pub id: &'static str,
    pub name: &'static str,
    aliases: Vec<&'static str>,
    pub sims: Vec<Sim>,
    pub km: Option<f32>,
    pub turns: Option<u32>,
    pub clockwise: bool,
    pub sources: &'static str,
    /// As fontes trazem instruções de pilotagem, não só o traçado.
    pub checked: bool,
    pub summary: &'static str,
    /// Vazio nas pistas que ainda não têm guia curva a curva.
    pub corners: Vec<GuideCorner>,
    pub map: Option<GuideMap>,
}

/// Traçado aberto da pista, em metros, com o norte para cima (y cresce para baixo).
pub struct GuideMap {
    pub points: Vec<[f32; 2]>,
    /// Onde fica cada curva de `corners`; `None` quando a posição é incerta.
    pub marks: Vec<Option<[f32; 2]>>,
    /// O primeiro ponto é a linha de chegada.
    pub starts_at_line: bool,
    pub credit: &'static str,
    pub note: &'static str,
}

pub struct GuideCorner {
    pub number: &'static str,
    pub name: &'static str,
    /// "D", "E" ou a sequência ("D-E"); vazio quando as fontes divergem.
    pub side: &'static str,
    pub pace: &'static str,
    pub gear: &'static str,
    pub brake: &'static str,
    pub tip: &'static str,
}

pub fn all() -> &'static [TrackGuide] {
    static ALL: OnceLock<Vec<TrackGuide>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut out: Vec<TrackGuide> = Vec::new();
        for line in [include_str!("../data/guias-1.txt"), include_str!("../data/guias-2.txt")]
            .into_iter()
            .flat_map(str::lines)
        {
            if let Some(h) = line.strip_prefix("# ") {
                out.push(header(h));
            } else if let Some(g) = out.last_mut() {
                if let Some(s) = line.strip_prefix("> ") {
                    g.summary = s;
                } else if !line.is_empty() {
                    g.corners.push(corner(line));
                }
            }
        }
        for line in include_str!("../data/mapas.txt").lines() {
            let id = line.split('|').next();
            if let Some(g) = out.iter_mut().find(|g| Some(g.id) == id) {
                g.map = Some(map(line));
            }
        }
        out.sort_by_key(|g| crate::setups::norm(g.name));
        out
    })
}

fn header(line: &'static str) -> TrackGuide {
    let mut f = line.split('|').map(str::trim);
    let mut next = || f.next().unwrap_or("");
    let (id, name, aliases, sims) = (next(), next(), next(), next());
    let (km, turns, way, sources) = (next(), next(), next(), next());
    TrackGuide {
        id,
        name,
        aliases: aliases.split(',').collect(),
        sims: [("LMU", Sim::Lmu), ("EVO", Sim::AcEvo), ("AMS2", Sim::Ams2)]
            .into_iter()
            .filter(|(k, _)| sims.split(' ').any(|s| s == *k))
            .map(|(_, s)| s)
            .collect(),
        km: km.parse().ok(),
        turns: turns.parse().ok(),
        clockwise: way == "H",
        sources: sources.trim_start_matches('~'),
        checked: !sources.is_empty() && !sources.starts_with('~'),
        summary: "",
        corners: Vec::new(),
        map: None,
    }
}

fn map(line: &'static str) -> GuideMap {
    let f: Vec<&'static str> = line.split('|').collect();
    let point = |s: &str| {
        let (x, y) = s.split_once(' ')?;
        Some([x.parse().ok()?, y.parse().ok()?])
    };
    let f1 = f[1] == "F1";
    GuideMap {
        points: f[2].split(',').filter_map(point).collect(),
        marks: f[3].split(',').filter(|s| !s.is_empty()).map(point).collect(),
        starts_at_line: f1,
        credit: if f1 {
            "f1-circuits, Tomislav Bacinger (licença MIT)"
        } else {
            "© colaboradores do OpenStreetMap (licença ODbL)"
        },
        note: f[4],
    }
}

fn corner(line: &'static str) -> GuideCorner {
    let mut f = line.split('|').map(str::trim);
    let mut next = || f.next().unwrap_or("");
    GuideCorner {
        number: next(),
        name: next(),
        side: next(),
        pace: next(),
        gear: next(),
        brake: next(),
        tip: next(),
    }
}

/// O guia de uma pista pelo nome que o jogo informa. Vence o apelido mais longo, para o
/// Nordschleife não cair no guia do circuito GP.
pub fn find(track: &str, layout: &str) -> Option<&'static TrackGuide> {
    let name = format!("{track} {layout}").replace('_', " ").to_lowercase();
    // O School usa só um pedaço de Sebring: o guia do circuito inteiro não vale para ele.
    if name.contains("sebring school") {
        return None;
    }
    all()
        .iter()
        .flat_map(|g| g.aliases.iter().map(move |a| (a.len(), g, *a)))
        .filter(|(_, _, a)| name.contains(a))
        .max_by_key(|(n, g, _)| (*n, g.id == "nordschleife"))
        .map(|(_, g, _)| g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guides_cover_the_three_games() {
        let count = |s| all().iter().filter(|g| g.sims.contains(&s)).count();
        assert_eq!((count(Sim::Lmu), count(Sim::AcEvo), count(Sim::Ams2)), (20, 19, 66));
        for g in all() {
            // LMU e AC EVO têm todas as pistas com guia; no AMS2 faltam as menos conhecidas.
            assert!(!g.corners.is_empty() || g.sims == [Sim::Ams2], "{}", g.name);
            assert_eq!(g.corners.is_empty(), g.summary.is_empty(), "{}", g.name);
            for c in &g.corners {
                assert!(
                    ["lenta", "média", "rápida", "pé embaixo"].contains(&c.pace),
                    "{} {}",
                    g.name,
                    c.name
                );
                assert!(
                    ["", "D", "E", "D-E", "E-D", "D-E-D"].contains(&c.side),
                    "{} {}",
                    g.name,
                    c.name
                );
                assert!(!c.name.is_empty() && c.number.parse::<u32>().is_ok());
            }
        }
    }

    #[test]
    fn maps_match_their_guides() {
        let dist = |a: &[f32; 2], b: &[f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        assert_eq!(all().iter().filter(|g| g.map.is_some()).count(), 47);
        for g in all() {
            let Some(m) = &g.map else { continue };
            assert_eq!(m.marks.len(), g.corners.len(), "{}", g.name);
            let n = m.points.len();
            let len: f32 = (0..n).map(|i| dist(&m.points[i], &m.points[(i + 1) % n])).sum();
            if let Some(km) = g.km {
                let off = (len / 1000.0 / km - 1.0).abs();
                assert!(off < 0.045, "{} {len}", g.name);
            }
            // Pela fórmula da área: com y para baixo, positivo é sentido horário.
            let area: f32 = (0..n)
                .map(|i| (m.points[i], m.points[(i + 1) % n]))
                .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
                .sum();
            if g.turns.is_some() && g.id != "suzuka" {
                assert_eq!(area > 0.0, g.clockwise, "{}", g.name);
            }
        }
    }

    #[test]
    fn finds_the_guide_from_game_names() {
        let id = |t, l| find(t, l).map(|g| g.id);
        assert_eq!(id("Monza", "GP"), Some("monza"));
        assert_eq!(id("Autodromo Nazionale Monza", ""), Some("monza"));
        assert_eq!(id("Nurburgring", "Nordschleife"), Some("nordschleife"));
        assert_eq!(id("Nurburgring", "GP"), Some("nurburgringgp"));
        assert_eq!(id("Michelin Raceway Road Atlanta", ""), Some("roadatlanta"));
        assert_eq!(id("Sebring International Raceway", ""), Some("sebring"));
        assert_eq!(id("Sebring School Circuit", ""), None);
        assert_eq!(id("Autódromo Demo", ""), None);
    }
}
