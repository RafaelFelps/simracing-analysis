//! Analisa as voltas do banco em texto: `cargo run -p sra-core --example relatorio`

use sra_core::analysis::{Grid, compare, corner_stats, detect_corners, summarize};
use sra_core::model::{Lap, fmt_time};
use sra_core::storage::Db;

fn main() -> anyhow::Result<()> {
    let db = Db::open_default()?;
    let mut laps: Vec<Lap> = db.metas()?.iter().map(|m| db.lap(m.id)).collect::<Result<_, _>>()?;
    laps.sort_by_key(|l| (l.meta.session_id, l.meta.lap_number));
    for l in &laps {
        let (m, s) = (&l.meta, &l.samples);
        let path: f32 = s
            .windows(2)
            .map(|w| (w[1].pos[0] - w[0].pos[0]).hypot(w[1].pos[2] - w[0].pos[2]))
            .sum();
        let jump = s.windows(2).map(|w| w[1].dist - w[0].dist).fold(0f32, f32::max);
        let back = s.windows(2).filter(|w| w[1].dist < w[0].dist).count();
        let (a, b) = (s[0].pos, s[s.len() - 1].pos);
        println!(
            "\n{} {} | volta {} {} válida={} boxes={} | {} amostras, dist {:.0}..{:.0}, percorrido {path:.0} m, maior salto {jump:.1} m, recuos {back}, fecha a {:.1} m, combustível {:.2}",
            m.track,
            m.car,
            m.lap_number,
            fmt_time(m.time),
            m.valid,
            m.pit,
            s.len(),
            s[0].dist,
            s[s.len() - 1].dist,
            (a[0] - b[0]).hypot(a[2] - b[2]),
            m.fuel_used
        );
        let g = Grid::new(l);
        for c in detect_corners(&g) {
            let x = corner_stats(&g, &c);
            println!(
                "  {:<4}{} ápice {:>5.0} m {:>4.0}° freia {:>5.0} entra {:>3.0} mín {:>3.0} km/h marcha {} acelera {:>5.0} tempo {:>6.3}",
                c.name,
                if c.right { "dir" } else { "esq" },
                g.dist(c.apex),
                c.angle_deg,
                x.brake_at.unwrap_or(-1.0),
                x.entry_speed,
                x.min_speed,
                x.gear,
                x.full_at.unwrap_or(-1.0),
                x.time
            );
        }
    }
    if let Some(s) = summarize(&laps) {
        println!(
            "\nresumo: melhor {} teórica {} limpas {} dicas {:?}",
            fmt_time(s.best),
            fmt_time(s.theoretical),
            s.clean,
            s.tips
        );
    }
    let Some(best) = laps
        .iter()
        .filter(|l| !l.meta.pit)
        .min_by(|a, b| a.meta.time.total_cmp(&b.meta.time))
    else {
        return Ok(());
    };
    for l in laps.iter().filter(|l| !l.meta.pit && l.meta.id != best.meta.id) {
        let c = compare(l, best);
        println!(
            "\nvolta {} contra {}: diferença final {:.3}, soma das curvas {:.3}",
            l.meta.lap_number,
            best.meta.lap_number,
            c.delta.last().unwrap(),
            c.killers.iter().map(|k| k.loss).sum::<f32>()
        );
        for k in c.killers.iter().take(4) {
            println!(
                "  {} {:+.3} {:?} | {}",
                c.corners[k.corner].name, k.loss, k.causes, k.tip
            );
        }
    }
    Ok(())
}
