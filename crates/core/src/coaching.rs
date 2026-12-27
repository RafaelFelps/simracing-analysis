//! Coaching Flows: uma curva por vez, com meta e critério de conclusão.

use crate::analysis::*;
use crate::model::*;
use serde::{Deserialize, Serialize};

const STEPS: usize = 3;
/// A etapa conclui com 3 acertos nas últimas 5 voltas limpas.
const HITS: usize = 3;
const WINDOW: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Flow {
    pub reference_id: i64,
    pub sim: Sim,
    pub track: String,
    pub layout: String,
    pub car: String,
    pub created_at: i64,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub corner: String,
    pub tip: String,
    pub causes: Vec<String>,
    pub baseline: f32,
    pub target: f32,
    /// Perda em cada volta tentada.
    pub attempts: Vec<f32>,
    pub done: bool,
}

impl Step {
    pub fn recent_hits(&self) -> usize {
        self.attempts
            .iter()
            .rev()
            .take(WINDOW)
            .filter(|a| **a <= self.target)
            .count()
    }
    pub fn needed() -> usize {
        HITS
    }
}

impl Flow {
    pub fn new(mine: &Lap, reference: &Lap) -> Option<Flow> {
        let cmp = compare(mine, reference);
        let steps: Vec<Step> = cmp
            .killers
            .iter()
            .filter(|k| k.loss > 0.05)
            .take(STEPS)
            .map(|k| Step {
                corner: cmp.corners[k.corner].name.clone(),
                tip: k.tip.clone(),
                causes: k.causes.clone(),
                baseline: k.loss,
                // Teto de 0,3 s: metade da perda de uma rodada não seria meta nenhuma.
                target: (k.loss * 0.5).clamp(0.03, 0.3),
                attempts: Vec::new(),
                done: false,
            })
            .collect();
        let m = &mine.meta;
        (!steps.is_empty()).then(|| Flow {
            reference_id: reference.meta.id,
            sim: m.sim,
            track: m.track.clone(),
            layout: m.layout.clone(),
            car: m.car.clone(),
            created_at: crate::now_unix(),
            steps,
        })
    }

    pub fn applies_to(&self, m: &LapMeta) -> bool {
        m.kind == LapKind::Own
            && m.clean()
            && (self.sim, &self.track, &self.layout, &self.car) == (m.sim, &m.track, &m.layout, &m.car)
    }

    pub fn current(&self) -> Option<usize> {
        self.steps.iter().position(|s| !s.done)
    }

    /// Registra uma volta nova na etapa atual. Devolve `true` se a etapa foi concluída.
    pub fn record(&mut self, lap: &Lap, reference: &Lap) -> bool {
        let Some(i) = self.current().filter(|_| self.applies_to(&lap.meta)) else {
            return false;
        };
        let cmp = compare(lap, reference);
        let step = &mut self.steps[i];
        let Some(k) = cmp.killers.iter().find(|k| cmp.corners[k.corner].name == step.corner) else {
            return false;
        };
        step.attempts.push(k.loss);
        step.done = step.recent_hits() >= HITS;
        step.done
    }
}
