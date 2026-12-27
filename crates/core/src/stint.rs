//! Consumo por volta e tempos da sessão, acompanhados ao vivo para o overlay.

use crate::model::Frame;
use std::collections::VecDeque;

/// O tempo oficial pode chegar um pouco antes ou depois de o carro cruzar a linha.
const PAIR_WINDOW: f64 = 5.0;
/// Voltas usadas na média de consumo.
const FUEL_LAPS: usize = 3;
/// Litros a mais entre duas leituras que indicam reabastecimento, e não ruído.
const REFUEL: f32 = 0.2;

#[derive(Default)]
pub struct Stint {
    combo: (String, String, String, String),
    lap: Option<Current>,
    prev_last: f32,
    prev_fuel: f32,
    prev_dist: f32,
    /// Volta recém-terminada (conta para o recorde?) e tempo recém-publicado, à espera do par.
    done: Option<(bool, f64)>,
    fresh: Option<(f32, f64)>,
    used: VecDeque<f32>,
    /// Última volta publicada pelo jogo.
    pub last: Option<f32>,
    /// Melhor volta limpa desde que o overlay abriu.
    pub best: Option<f32>,
    /// A última volta era limpa; `None` se não deu para acompanhá-la inteira.
    pub last_clean: Option<bool>,
}

struct Current {
    number: i32,
    /// Acompanhada desde a linha de chegada.
    whole: bool,
    valid: bool,
    pit: bool,
    refuel: bool,
    fuel: f32,
}

impl Current {
    fn new(f: &Frame, whole: bool) -> Self {
        Current {
            number: f.lap_number,
            whole,
            valid: true,
            pit: false,
            refuel: false,
            fuel: f.fuel,
        }
    }
}

impl Stint {
    /// `now` é um relógio qualquer em segundos.
    pub fn push(&mut self, f: &Frame, now: f64) {
        let combo = (f.track.clone(), f.layout.clone(), f.car.clone(), f.session.clone());
        let restarted = self.lap.as_ref().is_some_and(|l| f.lap_number < l.number);
        if combo != self.combo || restarted {
            // Reiniciar a sessão não muda o consumo do carro.
            let same_car = combo == self.combo;
            let used = std::mem::take(&mut self.used);
            *self = Stint {
                combo,
                prev_last: f.last_lap,
                prev_fuel: f.fuel,
                last: (f.last_lap > 0.0).then_some(f.last_lap),
                used: if same_car { used } else { VecDeque::new() },
                ..Default::default()
            };
        }
        if self.lap.as_ref().is_none_or(|l| l.number != f.lap_number) {
            let done = self.lap.replace(Current::new(f, true));
            match done {
                None => self.lap = Some(Current::new(f, false)),
                Some(l) => {
                    let used = l.fuel - f.fuel;
                    // Voltar para os boxes também zera o cronômetro, mas no meio da volta.
                    let l = Current {
                        whole: l.whole && self.prev_dist >= f.track_length * 0.9,
                        ..l
                    };
                    if l.whole && !l.pit && !l.refuel && used > 0.01 {
                        self.used.push_back(used);
                        if self.used.len() > FUEL_LAPS {
                            self.used.pop_front();
                        }
                    }
                    self.done = l.whole.then_some((l.valid && !l.pit, now));
                }
            }
        }
        if let Some(l) = &mut self.lap {
            l.valid &= f.lap_valid;
            l.pit |= f.in_pits;
            l.refuel |= f.fuel > self.prev_fuel + REFUEL;
        }
        self.prev_fuel = f.fuel;
        self.prev_dist = f.lap_dist;
        if f.last_lap != self.prev_last {
            self.prev_last = f.last_lap;
            if f.last_lap > 0.0 {
                self.last = Some(f.last_lap);
                self.last_clean = None;
                self.fresh = Some((f.last_lap, now));
            }
        }
        self.done = self.done.filter(|d| now - d.1 < PAIR_WINDOW);
        self.fresh = self.fresh.filter(|t| now - t.1 < PAIR_WINDOW);
        if let (Some((clean, _)), Some((time, _))) = (self.done, self.fresh) {
            (self.done, self.fresh) = (None, None);
            self.last_clean = Some(clean);
            if clean {
                self.best = Some(self.best.map_or(time, |b| b.min(time)));
            }
        }
    }

    /// Média das últimas voltas completas, em litros.
    pub fn fuel_per_lap(&self) -> Option<f32> {
        (!self.used.is_empty()).then(|| self.used.iter().sum::<f32>() / self.used.len() as f32)
    }

    /// A volta em andamento ainda está limpa.
    pub fn valid(&self) -> bool {
        self.lap.as_ref().is_none_or(|l| l.valid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Car {
        s: Stint,
        f: Frame,
        now: f64,
    }

    impl Car {
        fn new() -> Self {
            let f = Frame {
                fuel: 50.0,
                lap_valid: true,
                ..Default::default()
            };
            Car {
                s: Stint::default(),
                f,
                now: 0.0,
            }
        }

        fn tick(&mut self, dt: f64, change: impl FnOnce(&mut Frame)) {
            change(&mut self.f);
            self.now += dt;
            self.s.push(&self.f, self.now);
        }

        /// Uma volta inteira; o tempo oficial chega meio segundo depois da linha.
        fn lap(&mut self, time: f32, used: f32, during: impl FnOnce(&mut Frame)) {
            self.tick(30.0, during);
            self.tick(60.0, |f| {
                f.fuel -= used;
                f.lap_number += 1;
                (f.lap_valid, f.in_pits) = (true, false);
            });
            self.tick(0.5, |f| f.last_lap = time);
        }
    }

    #[test]
    fn averages_only_whole_racing_laps() {
        let mut c = Car::new();
        c.tick(0.1, |_| {});
        // O overlay abriu no meio desta volta.
        c.lap(90.0, 0.5, |_| {});
        assert_eq!((c.s.fuel_per_lap(), c.s.best, c.s.last), (None, None, Some(90.0)));
        c.lap(91.0, 3.0, |_| {});
        c.lap(92.0, 2.0, |_| {});
        assert!((c.s.fuel_per_lap().unwrap() - 2.5).abs() < 1e-3);
        // Reabasteceu, e depois passou pelos boxes: nenhuma das duas conta.
        c.lap(93.0, 2.0, |f| f.fuel += 20.0);
        c.lap(94.0, 1.0, |f| f.in_pits = true);
        assert!((c.s.fuel_per_lap().unwrap() - 2.5).abs() < 1e-3);
    }

    #[test]
    fn best_ignores_laps_that_were_annulled() {
        let mut c = Car::new();
        c.tick(0.1, |_| {});
        c.lap(100.0, 1.0, |_| {});
        c.lap(95.0, 1.0, |_| {});
        c.lap(90.0, 1.0, |f| f.lap_valid = false);
        assert_eq!(
            (c.s.last, c.s.last_clean, c.s.best),
            (Some(90.0), Some(false), Some(95.0))
        );
        // Tempo publicado um instante antes de o contador de voltas mudar.
        c.tick(80.0, |f| f.last_lap = 94.0);
        c.tick(0.1, |f| f.lap_number += 1);
        assert_eq!((c.s.last_clean, c.s.best), (Some(true), Some(94.0)));
    }

    #[test]
    fn a_lap_abandoned_halfway_does_not_count() {
        let mut c = Car::new();
        c.f.track_length = 1000.0;
        c.tick(0.1, |_| {});
        c.lap(100.0, 1.0, |f| f.lap_dist = 990.0);
        c.lap(99.0, 0.3, |f| f.lap_dist = 400.0);
        assert_eq!((c.s.fuel_per_lap(), c.s.best), (None, None));
        c.lap(98.0, 2.0, |f| f.lap_dist = 990.0);
        assert_eq!(c.s.best, Some(98.0));
    }

    #[test]
    fn restart_clears_times_but_keeps_consumption() {
        let mut c = Car::new();
        c.tick(0.1, |_| {});
        c.lap(100.0, 1.0, |_| {});
        c.lap(95.0, 2.0, |_| {});
        c.tick(1.0, |f| (f.lap_number, f.last_lap, f.fuel) = (0, 0.0, 50.0));
        assert_eq!((c.s.last, c.s.best), (None, None));
        assert!(c.s.fuel_per_lap().is_some());
        c.tick(1.0, |f| f.car = "Outro".into());
        assert_eq!(c.s.fuel_per_lap(), None);
    }
}
