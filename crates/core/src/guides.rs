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
    fn finds_the_guide_from_game_names() {
        let id = |t, l| find(t, l).map(|g| g.id);
        assert_eq!(id("Monza", "GP"), Some("monza"));
        assert_eq!(id("Autodromo Nazionale Monza", ""), Some("monza"));
        assert_eq!(id("Nurburgring", "Nordschleife"), Some("nordschleife"));
        assert_eq!(id("Nurburgring", "GP"), Some("nurburgringgp"));
        assert_eq!(id("Michelin Raceway Road Atlanta", ""), Some("roadatlanta"));
        assert_eq!(id("Autódromo Demo", ""), None);
    }
}
