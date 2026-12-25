//! What a fixed gun can see.

use super::*;

const RAYS: usize = 360;
const SIGHT_STEP: f32 = 10.0;

/// Which ground a fixed gun can see, one ray per degree.
pub struct Sight {
    from: P,
    len: usize,
    /// Empty on a flat map, where everything is seen.
    seen: Vec<bool>,
}

impl Sight {
    /// Steps along a ray to cover `reach` metres.
    pub(super) fn steps(map: &Map, reach: f32) -> usize {
        (reach.min(map.w.hypot(map.h)) / SIGHT_STEP) as usize + 2
    }

    pub(super) fn new(map: &Map, from: P, own: Option<usize>, len: usize) -> Sight {
        let mut seen = Vec::new();
        if !map.elev.h.is_empty() {
            seen = vec![false; RAYS * len];
            let eye = map.ground(from) + own.map_or(0.0, |o| map.buildings[o].height) + 1.5;
            for ray in 0..RAYS {
                let (sin, cos) = (ray as f32 / RAYS as f32 * std::f32::consts::TAU).sin_cos();
                let mut horizon = f32::MIN;
                for i in 1..len {
                    let d = i as f32 * SIGHT_STEP;
                    let q = p(from.x + cos * d, from.y + sin * d);
                    if q.x < -SIGHT_STEP || q.y < -SIGHT_STEP || q.x > map.w + SIGHT_STEP || q.y > map.h + SIGHT_STEP {
                        break;
                    }
                    let ground = map.ground(q);
                    seen[ray * len + i] = (ground + 1.5 - eye) / d >= horizon;
                    horizon = horizon.max((ground - eye) / d);
                }
            }
        }
        Sight { from, len, seen }
    }

    pub fn sees(&self, q: P) -> bool {
        let i = (q.dist(self.from) / SIGHT_STEP).round() as usize;
        if self.seen.is_empty() || i == 0 {
            return true;
        }
        let turn = (q.y - self.from.y).atan2(q.x - self.from.x) / std::f32::consts::TAU;
        let ray = (turn.rem_euclid(1.0) * RAYS as f32).round() as usize % RAYS;
        i < self.len && self.seen[ray * self.len + i]
    }
}
