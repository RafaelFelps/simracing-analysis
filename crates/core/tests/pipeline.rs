use sra_core::{analysis::*, coaching::Flow, demo, lapfile, live::LiveRef, model::*, setups, storage::Db};
use std::sync::OnceLock;

fn laps() -> &'static [Lap] {
    static L: OnceLock<Vec<Lap>> = OnceLock::new();
    L.get_or_init(demo::session)
}

fn reference() -> &'static Lap {
    laps().last().unwrap()
}

#[test]
fn records_complete_laps_with_official_time() {
    assert_eq!(laps().len(), 9);
    for l in laps() {
        let end = l.samples.last().unwrap();
        assert!(l.meta.clean() && end.dist > l.meta.track_length * 0.99);
        assert!(
            l.meta.time > end.t && l.meta.time - end.t < 0.2,
            "{} {}",
            l.meta.time,
            end.t
        );
        assert!((l.meta.thirds.iter().sum::<f32>() - l.meta.time).abs() < 0.01);
    }
    assert!(reference().meta.time < laps()[0].meta.time);
}

#[test]
fn delta_ends_at_time_difference_and_segments_add_up() {
    let c = compare(&laps()[0], reference());
    let gap = laps()[0].meta.time - reference().meta.time;
    assert!((c.delta.last().unwrap() - gap).abs() < 0.02);
    let sum: f32 = c.killers.iter().map(|k| k.loss).sum();
    assert!((sum - gap).abs() < 0.05, "{sum} {gap}");
    assert!((4..=20).contains(&c.corners.len()), "{} curvas", c.corners.len());
    assert!(
        c.corners
            .windows(2)
            .all(|w| w[0].seg.1 == w[1].seg.0 && w[0].end <= w[1].start)
    );
    for k in &c.killers {
        assert!((k.phases.iter().sum::<f32>() - k.loss).abs() < 0.001);
    }
}

#[test]
fn finds_the_planted_mistake() {
    // A volta 0 perde aderência em 42% da pista; a volta 1 não.
    let c = compare(&laps()[0], reference());
    let worst = &c.corners[c.killers[0].corner];
    let n = c.mine.n() as f32;
    let (a, b) = (worst.seg.0 as f32 / n, worst.seg.1 as f32 / n);
    assert!(a < 0.45 && b > 0.39, "pior trecho {a}..{b}");
    assert!(!c.killers[0].causes.is_empty());
}

#[test]
fn same_lap_has_no_killers() {
    let c = compare(reference(), reference());
    assert!(c.killers.iter().all(|k| k.loss.abs() < 1e-4 && k.causes.is_empty()));
}

#[test]
fn summary_theoretical_is_not_slower_than_best() {
    let s = summarize(&laps()[..8]).unwrap();
    assert!(s.theoretical <= s.best && s.best <= s.average && s.clean == 8);
}

#[test]
fn flow_advances_after_three_hits() {
    let mut f = Flow::new(&laps()[0], reference()).unwrap();
    assert!(!f.record(&laps()[0], reference()));
    // A própria referência é importada; como volta do piloto, ela cumpre a meta.
    let mut good = reference().clone();
    good.meta.kind = LapKind::Own;
    let done: Vec<bool> = (0..3).map(|_| f.record(&good, reference())).collect();
    assert_eq!(done, [false, false, true]);
    assert_ne!(f.current(), Some(0));
}

#[test]
fn live_reference_tracks_delta_and_next_corner() {
    let r = LiveRef::new(reference());
    let mid = &reference().samples[reference().samples.len() / 2];
    assert!((r.delta(mid.dist, mid.t + 0.5) - 0.5).abs() < 0.05);
    let n = r.next(0.0).unwrap();
    assert!(n.to_apex > 0.0);
    // Depois da última curva, a próxima é a primeira da volta seguinte.
    let n = r.next(r.grid.len - 1.0).unwrap();
    assert!(n.corner.name == "C1" || n.to_apex > 0.0);
}

#[test]
fn mirror_detection_follows_steering() {
    let mut s = reference().samples.clone();
    assert_eq!(sra_core::recorder::needs_mirror(&s), Some(false));
    s.iter_mut().for_each(|x| x.pos[2] = -x.pos[2]);
    assert_eq!(sra_core::recorder::needs_mirror(&s), Some(true));
}

#[test]
fn storage_and_file_round_trip() {
    let db = Db::memory().unwrap();
    let mut ids = Vec::new();
    for l in laps() {
        ids.push(db.save_lap(&mut l.clone()).unwrap());
    }
    let back = db.lap(ids[3]).unwrap();
    assert_eq!(back.samples, laps()[3].samples);
    assert_eq!(db.metas().unwrap().len(), 9);
    // Sem escolha: a mais rápida. Com escolha: a escolhida.
    assert_eq!(db.reference_for(&back.meta).unwrap().unwrap().meta.id, ids[8]);
    db.set_reference(&back.meta, Some(ids[1])).unwrap();
    assert_eq!(db.reference_for(&back.meta).unwrap().unwrap().meta.id, ids[1]);

    let bytes = lapfile::encode(&back).unwrap();
    assert!(lapfile::decode(&bytes).is_ok());
    assert!(lapfile::decode(&bytes[..bytes.len() / 2]).is_err());
    assert!(lapfile::decode(b"PK nada disso").is_err());
    let mut bad = back.clone();
    bad.samples[20].speed = f32::NAN;
    assert!(lapfile::decode(&lapfile::encode(&bad).unwrap()).is_err());
}

#[test]
fn track_guess() {
    let known: Vec<String> = [
        "Spa",
        "Lemans",
        "Circuit Of The Americas",
        "Monza",
        "Watkins Glen International",
        "Watkinsglen Short",
    ]
    .map(String::from)
    .to_vec();
    let g = |s: &str| guess(s, &known);
    assert_eq!(g("HYMO_LMGT3_BMW_Spa_Q.svm"), "Spa");
    assert_eq!(g("Ferrari 499P COTA race.svm"), "Circuit Of The Americas");
    assert_eq!(g("le_mans_r.svm"), "Lemans");
    assert_eq!(g("spare_tyres.svm"), "");
}

fn guess(s: &str, known: &[String]) -> String {
    setups::guess_track(s, known).unwrap_or_default()
}

#[test]
fn setup_import_and_install_with_backup() {
    let tmp = std::env::temp_dir().join(format!("sra-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let (game, lib, dl) = (tmp.join("game"), tmp.join("lib"), tmp.join("dl"));
    std::fs::create_dir_all(game.join("Monza")).unwrap();
    std::fs::create_dir_all(&dl).unwrap();
    let roots = setups::Roots::from([(Sim::Lmu, game.clone()), (Sim::Ac, tmp.join("ac"))]);

    let f = dl.join("bmw_monza_r.svm");
    std::fs::write(&f, "VehicleClassSetting=\"LMGT3 BMW\"\n[GENERAL]\n").unwrap();
    let mut s = setups::import(&f, None, &roots, &lib).unwrap().remove(0);
    assert_eq!(
        (s.sim, s.track.as_str(), s.car.as_str()),
        (Sim::Lmu, "Monza", "LMGT3 BMW")
    );

    std::fs::write(game.join("Monza/bmw_monza_r.svm"), "meu setup antigo").unwrap();
    let to = setups::install(&mut s, &roots).unwrap();
    assert!(std::fs::read_to_string(&to).unwrap().contains("LMGT3"));
    let baks: Vec<_> = std::fs::read_dir(game.join("Monza"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".bak-"))
        .collect();
    assert_eq!(std::fs::read_to_string(baks[0].path()).unwrap(), "meu setup antigo");

    // Pista maliciosa não escapa da pasta do jogo.
    s.track = "..\\..\\fora".into();
    assert!(setups::target(&s, &roots).unwrap().starts_with(&game));
    s.track = "..".into();
    assert!(setups::target(&s, &roots).is_err());

    // .ini que não é setup do AC é ignorado.
    let ini = dl.join("config.ini");
    std::fs::write(&ini, "[VIDEO]\nX=1\n").unwrap();
    assert!(setups::import(&ini, None, &roots, &lib).is_err());
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn spin_is_reported_as_a_mistake() {
    let r = reference();
    let c = compare(r, r);
    let k = &c.corners[2];
    let (a, b) = (c.reference.dist(k.start), c.reference.dist(k.end));
    let mut lap = r.clone();
    let mut lost = 0.0;
    for s in &mut lap.samples {
        if s.dist > a && s.dist < b {
            s.speed *= 0.3;
            lost = 8.0 * (s.dist - a) / (b - a);
        }
        s.t += lost;
    }
    lap.meta.time += lost;
    let c = compare(&lap, r);
    let flow = Flow::new(&lap, r).unwrap();
    assert!(flow.steps[0].target <= 0.3);
    let worst = &c.killers[0];
    assert_eq!(worst.corner, 2);
    assert_eq!(worst.causes.len(), 1);
    assert!(worst.causes[0].starts_with("Rodou"), "{:?}", worst.causes);
}
