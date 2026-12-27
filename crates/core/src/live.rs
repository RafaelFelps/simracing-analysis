//! Comparação ao vivo com a volta de referência, usada pelo overlay.

use crate::analysis::*;
use crate::model::*;

pub struct LiveRef {
    pub meta: LapMeta,
    pub grid: Grid,
    pub corners: Vec<Corner>,
    pub stats: Vec<CornerStats>,
}

pub struct NextCorner<'a> {
    pub corner: &'a Corner,
    pub stats: &'a CornerStats,
    /// Metros até o ponto de freada; negativo depois dele.
    pub to_brake: Option<f32>,
    pub to_apex: f32,
}

impl LiveRef {
    pub fn new(lap: &Lap) -> Self {
        let grid = Grid::new(lap);
        let corners = detect_corners(&grid);
        let stats = corners.iter().map(|c| corner_stats(&grid, c)).collect();
        LiveRef {
            meta: lap.meta.clone(),
            grid,
            corners,
            stats,
        }
    }

    pub fn delta(&self, dist: f32, time: f32) -> f32 {
        time - self.grid.t[self.grid.idx(dist)]
    }

    pub fn next(&self, dist: f32) -> Option<NextCorner<'_>> {
        let len = self.grid.len;
        let i = self.stats.iter().position(|s| s.min_at > dist).unwrap_or(0);
        let s = self.stats.get(i)?;
        let ahead = |d: f32| if s.min_at > dist { d - dist } else { d - dist + len };
        Some(NextCorner {
            corner: &self.corners[i],
            stats: s,
            to_brake: s.brake_at.map(ahead),
            to_apex: ahead(s.min_at),
        })
    }
}
