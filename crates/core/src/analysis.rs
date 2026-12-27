//! Análise por distância: curvas, comparação de voltas, "timekillers" e resumo.

use crate::model::*;

/// Volta reamostrada em passos iguais de distância.
#[derive(Debug, Clone, Default)]
pub struct Grid {
    pub len: f32,
    pub ds: f32,
    pub t: Vec<f32>,
    /// km/h
    pub speed: Vec<f32>,
    pub throttle: Vec<f32>,
    pub brake: Vec<f32>,
    pub steer: Vec<f32>,
    pub gear: Vec<i8>,
    pub rpm: Vec<f32>,
    pub pos: Vec<[f32; 3]>,
    pub abs: Vec<bool>,
    pub tc: Vec<bool>,
    /// Curvatura em 1/m; positiva = direita.
    pub curv: Vec<f32>,
}

pub fn grid_points(len: f32) -> usize {
    ((len / 2.0) as usize).clamp(500, 12_000)
}

impl Grid {
    pub fn new(lap: &Lap) -> Grid {
        Self::with_points(lap, grid_points(lap.meta.track_length))
    }

    pub fn with_points(lap: &Lap, n: usize) -> Grid {
        let len = lap.meta.track_length;
        let ds = len / (n - 1) as f32;
        let mut s = lap.samples.clone();
        if let (Some(&a), Some(&b)) = (s.first(), s.last()) {
            if a.dist > 0.0 {
                s.insert(0, Sample { dist: 0.0, t: 0.0, ..a });
            }
            if b.dist < len {
                s.push(Sample {
                    dist: len,
                    t: lap.meta.time.max(b.t),
                    ..b
                });
            }
        }
        let mut g = Grid {
            len,
            ds,
            ..Default::default()
        };
        let mut j = 0;
        for i in 0..n {
            let d = i as f32 * ds;
            while j + 2 < s.len() && s[j + 1].dist < d {
                j += 1;
            }
            let (a, b) = (&s[j], &s[j + 1]);
            let k = ((d - a.dist) / (b.dist - a.dist).max(1e-3)).clamp(0.0, 1.0);
            let mix = |x: f32, y: f32| x + (y - x) * k;
            let near = if k < 0.5 { a } else { b };
            g.t.push(mix(a.t, b.t));
            g.speed.push(mix(a.speed, b.speed) * 3.6);
            g.throttle.push(mix(a.throttle, b.throttle));
            g.brake.push(mix(a.brake, b.brake));
            g.steer.push(mix(a.steer, b.steer));
            g.rpm.push(mix(a.rpm, b.rpm));
            g.pos.push(std::array::from_fn(|c| mix(a.pos[c], b.pos[c])));
            g.gear.push(near.gear);
            g.abs.push(near.abs);
            g.tc.push(near.tc);
        }
        g.curv = curvature(&g, &s);
        g
    }

    pub fn n(&self) -> usize {
        self.t.len()
    }

    pub fn idx(&self, dist: f32) -> usize {
        ((dist / self.ds).round().max(0.0) as usize).min(self.n().saturating_sub(1))
    }

    pub fn dist(&self, i: usize) -> f32 {
        i as f32 * self.ds
    }

    /// Distância em que a volta estava no instante `t`.
    pub fn dist_at(&self, t: f32) -> f32 {
        let i = self.t.partition_point(|x| *x < t).clamp(1, self.n() - 1);
        let (a, b) = (self.t[i - 1], self.t[i]);
        (i as f32 - 1.0 + ((t - a) / (b - a).max(1e-4)).clamp(0.0, 1.0)) * self.ds
    }

    /// Instante em que a volta passou por `dist`.
    pub fn time_at(&self, dist: f32) -> f32 {
        let x = (dist / self.ds).clamp(0.0, (self.n() - 1) as f32);
        let i = (x as usize).min(self.n() - 2);
        self.t[i] + (self.t[i + 1] - self.t[i]) * (x - i as f32)
    }

    /// Falso para rivais cujo jogo não publica os pedais.
    pub fn has_pedals(&self) -> bool {
        self.throttle.iter().any(|x| *x > 0.05)
    }

    pub fn has_pos(&self) -> bool {
        self.pos.iter().any(|p| (p[0] - self.pos[0][0]).abs() > 50.0)
    }
}

fn curvature(g: &Grid, samples: &[Sample]) -> Vec<f32> {
    let n = g.n();
    let w = ((8.0 / g.ds).round() as usize).max(1);
    let raw: Vec<f32> = if g.has_pos() {
        (0..n)
            .map(|i| {
                let (a, b, c) = (g.pos[i.saturating_sub(w)], g.pos[i], g.pos[(i + w).min(n - 1)]);
                let (u, v) = ([b[0] - a[0], b[2] - a[2]], [c[0] - b[0], c[2] - b[2]]);
                let (lu, lv) = (u[0].hypot(u[1]), v[0].hypot(v[1]));
                if lu < 0.5 || lv < 0.5 {
                    return 0.0;
                }
                (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]) / ((lu + lv) / 2.0)
            })
            .collect()
    } else {
        // Sem posição: estima pela força lateral, com o sinal do volante.
        let mut j = 0;
        (0..n)
            .map(|i| {
                while j + 1 < samples.len() && samples[j + 1].dist < g.dist(i) {
                    j += 1;
                }
                let v = (g.speed[i] / 3.6).max(8.0);
                samples[j].lat_g.abs() * 9.81 / (v * v) * g.steer[i].signum()
            })
            .collect()
    };
    smooth(&raw, ((10.0 / g.ds).round() as usize).max(1))
}

fn smooth(x: &[f32], r: usize) -> Vec<f32> {
    let mut acc = vec![0.0f64; x.len() + 1];
    for (i, v) in x.iter().enumerate() {
        acc[i + 1] = acc[i] + *v as f64;
    }
    (0..x.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(r), (i + r + 1).min(x.len()));
            ((acc[b] - acc[a]) / (b - a) as f64) as f32
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Corner {
    pub name: String,
    pub right: bool,
    pub start: usize,
    pub apex: usize,
    pub end: usize,
    /// O trecho vai da freada até a freada seguinte; os trechos cobrem a volta inteira.
    pub seg: (usize, usize),
    pub angle_deg: f32,
}

impl Corner {
    /// Onde terminam a entrada, o meio e a saída, em índices da volta.
    pub fn phases(&self) -> [(usize, usize); 3] {
        let (a, b) = self.seg;
        let mid = (self.start + self.apex) / 2;
        let out = self.end.min(b);
        [(a, mid), (mid, out), (out, b)]
    }
}

pub fn detect_corners(g: &Grid) -> Vec<Corner> {
    let n = g.n();
    let turning = |i: usize| {
        let v = g.speed[i] / 3.6;
        g.curv[i].abs() > 0.0015 && g.curv[i].abs() * v * v > 5.5
    };
    let mut runs: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < n {
        if !turning(i) {
            i += 1;
            continue;
        }
        let s = i;
        while i < n && turning(i) && g.curv[i].signum() == g.curv[s].signum() {
            i += 1;
        }
        match runs.last_mut() {
            Some(r) if g.curv[r.0].signum() == g.curv[s].signum() && (s - r.1) as f32 * g.ds < 40.0 => r.1 = i - 1,
            _ => runs.push((s, i - 1)),
        }
    }
    let angle = |r: &(usize, usize)| (r.0..=r.1).map(|i| g.curv[i] * g.ds).sum::<f32>().to_degrees();
    runs.retain(|r| angle(r).abs() > 12.0);

    let mut out: Vec<Corner> = Vec::new();
    for (k, r) in runs.iter().enumerate() {
        let (lo, hi) = (r.0..=r.1).fold((f32::MAX, 0f32), |a, i| (a.0.min(g.speed[i]), a.1.max(g.speed[i])));
        // Curva sem variação de velocidade: o ápice é onde ela mais fecha.
        let key = |i: &usize| {
            if hi - lo > hi * 0.03 {
                g.speed[*i]
            } else {
                -g.curv[*i].abs()
            }
        };
        let apex = (r.0..=r.1).min_by(|a, b| key(a).total_cmp(&key(b))).unwrap();
        let prev_end = out.last().map_or(0, |c| c.end);
        let mut b = r.0;
        let gap = (15.0 / g.ds) as usize;
        while b > prev_end && (b.saturating_sub(gap)..=b).any(|j| j > prev_end && g.brake[j] > 0.05) {
            b -= 1;
        }
        let margin = (60.0 / g.ds) as usize;
        let seg0 = b.saturating_sub(margin).max(prev_end);
        if let Some(p) = out.last_mut() {
            p.seg.1 = seg0;
        }
        let a = angle(r);
        out.push(Corner {
            name: format!("C{}", k + 1),
            right: a > 0.0,
            start: r.0,
            apex,
            end: r.1,
            seg: (if k == 0 { 0 } else { seg0 }, n - 1),
            angle_deg: a.abs(),
        });
    }
    out
}

/// O que o piloto fez em uma curva. Distâncias em metros desde a linha.
#[derive(Debug, Clone, Default)]
pub struct CornerStats {
    pub brake_at: Option<f32>,
    pub peak_brake: f32,
    pub entry_speed: f32,
    pub min_speed: f32,
    pub min_at: f32,
    pub throttle_at: Option<f32>,
    pub full_at: Option<f32>,
    pub exit_speed: f32,
    pub gear: i8,
    pub coast: f32,
    pub abs_time: f32,
    pub lifts: u32,
    pub time: f32,
}

pub fn corner_stats(g: &Grid, c: &Corner) -> CornerStats {
    let (a, b) = c.seg;
    let m = |x: f32| (x / g.ds) as usize;
    let last = g.n() - 1;
    let (ca, cb) = (c.start.saturating_sub(m(20.0)).max(a), (c.end + m(20.0)).min(b));
    let min_i = (ca..=cb)
        .min_by(|x, y| g.speed[*x].total_cmp(&g.speed[*y]))
        .unwrap_or(c.apex);
    let from = a.saturating_sub(m(40.0));
    let brake_i = (from..=min_i).find(|i| g.brake[*i] > 0.1);
    let throttle_i = (min_i..b).find(|i| g.throttle[*i] > 0.3);
    let full_i = throttle_i.and_then(|t| (t..b).find(|i| g.throttle[*i] > 0.95));
    let mut s = CornerStats {
        brake_at: brake_i.map(|i| g.dist(i)),
        peak_brake: (from..=min_i).map(|i| g.brake[i]).fold(0.0, f32::max),
        entry_speed: g.speed[brake_i.unwrap_or(c.start)],
        min_speed: g.speed[min_i],
        min_at: g.dist(min_i),
        throttle_at: throttle_i.map(|i| g.dist(i)),
        full_at: full_i.map(|i| g.dist(i)),
        exit_speed: g.speed[(c.end + m(40.0)).min(b)],
        gear: g.gear[min_i],
        time: g.t[b] - g.t[a],
        ..Default::default()
    };
    for i in a..b.min(last) {
        let dt = g.t[i + 1] - g.t[i];
        if g.throttle[i] < 0.05 && g.brake[i] < 0.05 {
            s.coast += dt;
        }
        if g.abs[i] {
            s.abs_time += dt;
        }
    }
    if let Some(t) = throttle_i {
        let mut peak = 0f32;
        for &v in g.throttle.get(t..cb).unwrap_or(&[]) {
            peak = peak.max(v);
            if v < peak - 0.25 {
                s.lifts += 1;
                peak = v;
            }
        }
    }
    s
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Entry,
    Mid,
    Exit,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Entry => "na entrada",
            Phase::Mid => "no meio",
            Phase::Exit => "na saída",
        }
    }
}

/// Tempo perdido (positivo) ou ganho em uma curva, com as causas.
#[derive(Debug, Clone)]
pub struct TimeKiller {
    pub corner: usize,
    pub loss: f32,
    pub phases: [f32; 3],
    pub causes: Vec<String>,
    pub tip: String,
    pub mine: CornerStats,
    pub reference: CornerStats,
}

impl TimeKiller {
    pub fn worst_phase(&self) -> Phase {
        let i = (0..3)
            .max_by(|a, b| self.phases[*a].total_cmp(&self.phases[*b]))
            .unwrap();
        [Phase::Entry, Phase::Mid, Phase::Exit][i]
    }
}

pub struct Comparison {
    pub mine: Grid,
    pub reference: Grid,
    pub corners: Vec<Corner>,
    /// Minha volta menos a referência; positivo = atrás.
    pub delta: Vec<f32>,
    /// Um item por curva, do maior prejuízo ao menor.
    pub killers: Vec<TimeKiller>,
}

pub fn compare(mine: &Lap, reference: &Lap) -> Comparison {
    let n = grid_points(reference.meta.track_length);
    let r = Grid::with_points(reference, n);
    let m = Grid::with_points(mine, n);
    // Rival sem pedais: a referência não mostra a freada, então usa a do piloto.
    let corners = detect_corners(if r.has_pedals() { &r } else { &m });
    let delta: Vec<f32> = m.t.iter().zip(&r.t).map(|(a, b)| a - b).collect();
    let mut killers: Vec<_> = corners
        .iter()
        .enumerate()
        .map(|(i, c)| diagnose(i, c, &m, &r, &delta))
        .collect();
    killers.sort_by(|a, b| b.loss.total_cmp(&a.loss));
    Comparison {
        mine: m,
        reference: r,
        corners,
        delta,
        killers,
    }
}

fn diagnose(corner: usize, c: &Corner, m: &Grid, r: &Grid, delta: &[f32]) -> TimeKiller {
    let (a, b) = c.seg;
    let phases = c.phases().map(|(from, to)| delta[to] - delta[from]);
    let loss = delta[b] - delta[a];
    let (me, re) = (corner_stats(m, c), corner_stats(r, c));
    // (peso, causa, dica): o peso põe em primeiro o desvio mais relevante.
    let mut found: Vec<(f32, String, &str)> = Vec::new();
    let pedals = r.has_pedals();
    let dv = me.min_speed - re.min_speed;
    if pedals && let (Some(x), Some(y)) = (me.brake_at, re.brake_at) {
        let d = x - y;
        if d < -8.0 {
            found.push((
                -d / 10.0,
                format!("Freou {:.0} m antes", -d),
                "Avance o ponto de freada aos poucos, uns 5 m por volta, mantendo a mesma pressão inicial.",
            ));
        } else if d > 8.0 && (me.exit_speed < re.exit_speed - 2.0 || dv < -3.0) {
            found.push((
                d / 8.0,
                format!("Freou {d:.0} m depois e comprometeu a curva"),
                "Freie um pouco antes para chegar ao ápice com o carro apontado para a saída.",
            ));
        }
    } else if pedals && me.brake_at.is_some() && re.brake_at.is_none() && me.peak_brake > 0.15 {
        found.push((
            2.0,
            "Freou onde a referência não freia".into(),
            "Tente só aliviar o acelerador nesta curva em vez de frear.",
        ));
    }
    if pedals && re.peak_brake > 0.4 && me.peak_brake < re.peak_brake - 0.12 {
        found.push((
            (re.peak_brake - me.peak_brake) * 8.0,
            format!(
                "Pico de freio de {:.0}% contra {:.0}%",
                me.peak_brake * 100.0,
                re.peak_brake * 100.0
            ),
            "Bata mais forte no freio no início e vá soltando até o ápice.",
        ));
    }
    if dv < -3.0 {
        found.push((
            -dv / 4.0,
            format!("{:.0} km/h mais lento no ápice", -dv),
            "Solte o freio mais cedo e carregue mais velocidade até o ápice.",
        ));
    }
    if pedals
        && let (Some(x), Some(y)) = (me.throttle_at, re.throttle_at)
        && x - y > 8.0
    {
        found.push((
            (x - y) / 8.0,
            format!("Voltou ao acelerador {:.0} m depois", x - y),
            "Aponte o carro antes do ápice para poder acelerar mais cedo.",
        ));
    }
    if pedals && me.lifts > re.lifts {
        found.push((
            1.5,
            format!("Aliviou o acelerador {}x na saída", me.lifts - re.lifts),
            "Espere poder acelerar de uma vez só; abrir e fechar o acelerador custa mais que esperar.",
        ));
    }
    if pedals && me.coast - re.coast > 0.15 {
        found.push((
            (me.coast - re.coast) * 6.0,
            format!("{:.2} s a mais sem freio nem acelerador", me.coast - re.coast),
            "Encurte a transição: o carro deve estar freando ou acelerando.",
        ));
    }
    if me.exit_speed < re.exit_speed - 3.0 {
        found.push((
            (re.exit_speed - me.exit_speed) / 5.0,
            format!("Saiu {:.0} km/h mais lento", re.exit_speed - me.exit_speed),
            "Priorize a saída: a diferença se arrasta por toda a reta seguinte.",
        ));
    }
    // Rivais vêm sem ABS: sem nenhum registro na volta inteira, não há com o que comparar.
    if r.abs.contains(&true) && me.abs_time - re.abs_time > 0.3 {
        found.push((
            1.0,
            format!("ABS atuou {:.1} s a mais", me.abs_time - re.abs_time),
            "Alivie um pouco a pressão para frear no limite do ABS, não dentro dele.",
        ));
    }
    // Numa rodada ou escapada, as outras causas são só consequência do erro.
    if loss > 4.0 && me.min_speed < re.min_speed * 0.65 {
        found = vec![(
            0.0,
            format!("Rodou ou saiu da pista: caiu a {:.0} km/h", me.min_speed),
            "Foi um erro, não falta de ritmo. Entre com mais margem e só volte a apertar quando a curva sair limpa.",
        )];
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    let tip = match found.first() {
        _ if loss < 0.02 => "Aqui você está no ritmo da referência ou melhor.".to_string(),
        Some(f) => f.2.to_string(),
        None => "Diferença pequena e espalhada: compare a linha no mapa.".to_string(),
    };
    TimeKiller {
        corner,
        loss,
        phases,
        causes: found.into_iter().map(|f| f.1).collect(),
        tip,
        mine: me,
        reference: re,
    }
}

/// Volta teórica e regularidade, a partir das voltas limpas de um mesmo carro e pista.
pub struct Summary {
    pub best: f32,
    pub average: f32,
    /// Desvio padrão dos tempos.
    pub spread: f32,
    pub theoretical: f32,
    pub clean: usize,
    /// Por curva: (melhor tempo, desvio padrão).
    pub corners: Vec<(Corner, f32, f32)>,
    pub tips: Vec<String>,
}

pub fn summarize(laps: &[Lap]) -> Option<Summary> {
    let mut clean: Vec<&Lap> = laps.iter().filter(|l| l.meta.clean()).collect();
    clean.sort_by(|a, b| a.meta.time.total_cmp(&b.meta.time));
    let best = clean.first()?.meta.time;
    // Voltas muito lentas (tráfego, erro, resfriamento) distorcem a média.
    clean.retain(|l| l.meta.time < best * 1.07);
    let n = grid_points(clean[0].meta.track_length);
    let grids: Vec<Grid> = clean.iter().map(|l| Grid::with_points(l, n)).collect();
    let corners = detect_corners(&grids[0]);
    let times: Vec<f32> = clean.iter().map(|l| l.meta.time).collect();
    let (average, spread) = mean_std(&times);
    let per: Vec<(Corner, f32, f32)> = corners
        .into_iter()
        .map(|c| {
            let t: Vec<f32> = grids.iter().map(|g| g.t[c.seg.1] - g.t[c.seg.0]).collect();
            let b = t.iter().copied().fold(f32::INFINITY, f32::min);
            (c, b, mean_std(&t).1)
        })
        .collect();
    let theoretical = if per.is_empty() {
        best
    } else {
        per.iter().map(|p| p.1).sum::<f32>().min(best)
    };
    let mut tips = Vec::new();
    if clean.len() >= 3 {
        let worst = per.iter().max_by(|a, b| a.2.total_cmp(&b.2));
        if let Some(w) = worst.filter(|w| w.2 > 0.05) {
            tips.push(format!(
                "Sua curva menos regular é a curva {} (varia ±{:.2} s). Fixe uma referência visual de freada para ela.",
                w.0.name.trim_start_matches('C'),
                w.2
            ));
        }
        if best - theoretical > 0.15 {
            tips.push(format!(
                "Juntando seus melhores trechos, você já tem ritmo para {}: {:.2} s abaixo da sua melhor volta.",
                fmt_time(theoretical),
                best - theoretical
            ));
        }
        if spread > average * 0.01 {
            tips.push("Os tempos variam bastante. Busque repetir a mesma volta antes de forçar o ritmo.".into());
        }
    } else {
        tips.push("Complete pelo menos 3 voltas limpas para medir sua regularidade.".into());
    }
    // Volta de saída ou de boxes nunca vale, mas isso não é erro do piloto.
    let full = laps.iter().filter(|l| !l.meta.pit).count();
    let invalid = laps.iter().filter(|l| !l.meta.pit && !l.meta.valid).count();
    if invalid * 3 > full {
        tips.push(format!(
            "{invalid} de {full} voltas completas foram anuladas. Deixe uma margem na saída das curvas."
        ));
    }
    Some(Summary {
        best,
        average,
        spread,
        theoretical,
        clean: clean.len(),
        corners: per,
        tips,
    })
}

fn mean_std(x: &[f32]) -> (f32, f32) {
    let m = x.iter().sum::<f32>() / x.len().max(1) as f32;
    (
        m,
        (x.iter().map(|v| (v - m).powi(2)).sum::<f32>() / x.len().max(1) as f32).sqrt(),
    )
}

/// Instruções do guia de pista para uma curva.
pub fn guide_text(c: &Corner, s: &CornerStats) -> String {
    let side = if c.right { "direita" } else { "esquerda" };
    let shape = match c.angle_deg {
        a if a > 140.0 => "Grampo",
        a if a > 70.0 => "Curva fechada",
        a if a > 35.0 => "Curva média",
        _ => "Curva aberta",
    };
    let mut t = format!("{shape} à {side}. ");
    match s.brake_at {
        Some(b) => {
            t += &format!(
                "Freie em {b:.0} m, {:.0} m antes do ápice, a {:.0} km/h, com pico de {:.0}%. ",
                (s.min_at - b).max(0.0),
                s.entry_speed,
                s.peak_brake * 100.0
            )
        }
        None => t += "Sem freada. ",
    }
    t += &format!("Ápice a {:.0} km/h em {}ª. ", s.min_speed, s.gear.max(1));
    // Curva de pé embaixo: não há retomada para indicar.
    if let (Some(f), true) = (s.full_at, s.brake_at.is_some()) {
        t += &format!("Acelerador total em {f:.0} m.");
    }
    t
}
