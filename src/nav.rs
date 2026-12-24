//! How the living and the dead choose where to go.
//!
//! Far from their target everyone still reads one shared flow field, so the cost barely grows with the
//! horde. The chaos comes from what each one does locally: a zombie that sees someone runs at that
//! person, its cries pull in the ones around it, and the rest take their own lane and lurch. A civilian
//! runs from the zombies it can see, picking among eight directions.

use super::*;
use crate::map::{p, CELL, P};

/// Zombie field sweeps are spread over several steps so no single frame pays for one.
const SWEEP_CELLS: usize = 40_000;

/// Stable noise in 0..1.
fn noise(a: u64, b: u64) -> f32 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    (x >> 40) as f32 / (1u64 << 24) as f32
}

fn unit(x: f32, y: f32) -> P {
    let d = (x * x + y * y).sqrt();
    if d < 1e-4 {
        p(0.0, 0.0)
    } else {
        p(x / d, y / d)
    }
}

/// Where people are (for eyes) and where a zombie last saw one (for ears), in square buckets.
#[derive(Clone, Default)]
pub(super) struct Senses {
    start: Vec<u32>,
    people: Vec<P>,
    /// Position seen and the tick it was shouted.
    shouts: Vec<(P, u64)>,
}

/// A flood fill done a slice at a time.
#[derive(Clone, Default)]
pub(super) struct Sweep {
    field: Vec<u32>,
    queue: VecDeque<u32>,
    walls: bool,
    busy: bool,
}

impl Game {
    fn bucket_dims(&self) -> (usize, usize) {
        ((self.map.w / BUCKET) as usize + 1, (self.map.h / BUCKET) as usize + 1)
    }

    fn bucket(&self, q: P) -> usize {
        let (w, h) = self.bucket_dims();
        ((q.y / BUCKET) as usize).min(h - 1) * w + ((q.x / BUCKET) as usize).min(w - 1)
    }

    /// Can `a` see `b`: no building, water or standing wall in between.
    fn clear(&self, a: P, b: P) -> bool {
        let n = (a.dist(b) / CELL).ceil().max(1.0) as usize;
        (1..n).all(|i| {
            let t = i as f32 / n as f32;
            self.walkable(self.cell(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)))
        })
    }

    pub(super) fn index_people(&mut self) {
        let (w, h) = self.bucket_dims();
        let mut s = std::mem::take(&mut self.senses);
        s.shouts.resize(w * h, (p(0.0, 0.0), 0));
        s.start.clear();
        s.start.resize(w * h + 1, 0);
        let all = || self.civs.iter().map(|c| c.pos).chain(self.officers.iter().map(|o| o.pos));
        for q in all() {
            s.start[self.bucket(q)] += 1;
        }
        let mut sum = 0;
        for v in &mut s.start {
            sum += *v;
            *v = sum;
        }
        s.people.resize(sum as usize, p(0.0, 0.0));
        for q in all() {
            let b = self.bucket(q);
            s.start[b] -= 1;
            s.people[s.start[b] as usize] = q;
        }
        self.senses = s;
    }

    /// Calls `f` with the bucket of every square within `radius` of `at`.
    fn buckets_around(&self, at: P, radius: f32, mut f: impl FnMut(usize)) {
        let (w, h) = self.bucket_dims();
        let x1 = (((at.x + radius) / BUCKET) as usize).min(w - 1);
        let y1 = (((at.y + radius) / BUCKET) as usize).min(h - 1);
        for y in ((at.y - radius).max(0.0) / BUCKET) as usize..=y1 {
            for x in ((at.x - radius).max(0.0) / BUCKET) as usize..=x1 {
                f(y * w + x);
            }
        }
    }

    /// Someone in view, leaning towards the near ones but not all picking the same.
    fn spot_prey(&self, at: P, seed: u64) -> Option<P> {
        let sight = self.tune.zombie_sight;
        let mut best = None;
        let mut best_v = f32::MAX;
        self.buckets_around(at, sight, |b| {
            let people = &self.senses.people[self.senses.start[b] as usize..self.senses.start[b + 1] as usize];
            // A crowded square is only sampled, from a different place for each zombie.
            let first = (noise(seed, b as u64) * people.len() as f32) as usize;
            for k in 0..people.len().min(8) {
                let q = people[(first + k) % people.len()];
                let d = at.dist(q);
                let v = d * (0.5 + noise(seed, k as u64));
                if d <= sight && v < best_v && self.clear(at, q) {
                    best = Some(q);
                    best_v = v;
                }
            }
        });
        best
    }

    /// Looks for someone to chase; failing that, listens to the others.
    pub(super) fn sense(&mut self, z: &mut Zombie, seed: u64) {
        z.lock -= 0.5;
        if let Some(q) = self.spot_prey(z.pos, seed) {
            (z.prey, z.lock) = (q, 1.0);
            let b = self.bucket(z.pos);
            self.senses.shouts[b] = (q, self.tick);
        } else if z.lock <= 0.0 {
            let mut heard = None;
            self.buckets_around(z.pos, BUCKET, |b| {
                let (q, t) = self.senses.shouts[b];
                if t > 0 && self.tick - t < 20 {
                    heard = Some(q);
                }
            });
            if let Some(q) = heard {
                // Heard, not seen: no shout of their own, so a cry cannot echo for ever.
                (z.prey, z.lock) = (q, 0.5);
            }
        }
    }

    /// One zombie step: chase what it sees, else follow the field in its own lane.
    pub(super) fn lurch(&self, z: &mut Zombie, seed: u64, field: &[u32], speed: f32) {
        let c = self.cell(z.pos);
        let chasing = z.lock > 0.0 && z.pos.dist(z.prey) > 1.0 && {
            let near = unit(z.prey.x - z.pos.x, z.prey.y - z.pos.y);
            let ahead = z.pos.dist(z.prey).min(3.0 * CELL);
            self.clear(z.pos, p(z.pos.x + near.x * ahead, z.pos.y + near.y * ahead))
        };
        let pass = |_: usize, b: usize| self.walkable(b);
        let (target, sure) = if chasing {
            (z.prey, true)
        } else {
            // Any neighbour that gets closer will do; taste and crowding decide which.
            let mut best = None;
            let mut best_v = f32::MAX;
            let mood = self.tick / 30;
            self.neighbors(c, pass, |n| {
                if field[n] < field[c] {
                    let v = noise(seed ^ mood, n as u64) + 0.25 * self.zombies_at[n] as f32;
                    if v < best_v {
                        (best, best_v) = (Some(n), v);
                    }
                }
            });
            match best {
                Some(n) => (self.center(n), true),
                None if field[c] != UNREACHED => (self.center(c), false),
                None => (p(z.pos.x + z.off.x * 20.0, z.pos.y + z.off.y * 20.0), false),
            }
        };
        let want = unit(target.x + z.off.x - z.pos.x, target.y + z.off.y - z.pos.y);
        // Heading has momentum and sways from side to side.
        let phase = self.time * (2.0 + 3.0 * noise(seed, 1)) + 6.3 * noise(seed, 2);
        let sway = if sure { self.tune.zombie_wander * phase.sin() } else { 0.0 };
        z.dir = unit(z.dir.x * 0.6 + (want.x - want.y * sway) * 0.4, z.dir.y * 0.6 + (want.y + want.x * sway) * 0.4);
        let step = speed * DT;
        let next = p(z.pos.x + z.dir.x * step, z.pos.y + z.dir.y * step);
        let n = self.cell(next);
        if n == c || self.walkable(n) {
            z.pos = self.clamp(next);
        } else {
            z.dir = want;
            z.pos = self.advance(z.pos, target, step, pass);
        }
    }

    /// Which way to run: away from the zombies, down an open street, without dithering.
    fn escape(&self, civ: &Civ, seed: u64) -> P {
        let (mut x, mut y, mut n) = (0.0, 0.0, 0);
        self.zombies_near(civ.pos, self.tune.civ_panic_radius + 10.0, |i, d| {
            // Each one pushes the opposite way, the near ones much harder.
            let z = self.zombies[i].pos;
            let w = 1.0 / (d * d + 4.0);
            (x, y, n) = (x + (civ.pos.x - z.x) * w, y + (civ.pos.y - z.y) * w, n + 1);
            n < 32
        });
        if n == 0 {
            return civ.dir;
        }
        let away = unit(x, y);
        let turn = noise(seed, 7);
        let mut best = civ.dir;
        let mut best_v = f32::MIN;
        for k in 0..8 {
            let a = (k as f32 + turn) * std::f32::consts::FRAC_PI_4;
            let d = p(a.cos(), a.sin());
            let open = [4.0, 8.0, 14.0, 22.0].iter().take_while(|&&r| self.walkable(self.cell(p(civ.pos.x + d.x * r, civ.pos.y + d.y * r)))).count();
            let v = 4.0 * (d.x * away.x + d.y * away.y) + open as f32 + 0.8 * (d.x * civ.dir.x + d.y * civ.dir.y) + 1.5 * noise(seed ^ self.tick, k as u64);
            if v > best_v {
                (best, best_v) = (d, v);
            }
        }
        best
    }

    /// One panicked step.
    pub(super) fn flee(&self, civ: &mut Civ, i: u64, speed: f32) {
        let c = self.cell(civ.pos);
        if (self.tick + i) % 8 == 0 || civ.dir.x == 0.0 && civ.dir.y == 0.0 {
            civ.dir = self.escape(civ, i);
        }
        for attempt in 0..2 {
            let next = self.clamp(p(civ.pos.x + civ.dir.x * speed * DT, civ.pos.y + civ.dir.y * speed * DT));
            let n = self.cell(next);
            if next.dist(civ.pos) > 0.01 && (n == c || self.walkable(n)) {
                civ.pos = next;
                return;
            }
            if attempt == 0 {
                civ.dir = self.escape(civ, i ^ self.tick);
            }
        }
    }

    /// Is a zombie close enough, and in view, to set off panic? Returns where.
    pub(super) fn scare(&self, at: P) -> Option<P> {
        let mut seen = None;
        self.zombies_near(at, self.tune.civ_panic_radius, |i, _| {
            let z = self.zombies[i].pos;
            if self.clear(at, z) {
                seen = Some(z);
            }
            seen.is_none()
        });
        seen
    }

    /// Advances the long-range fields: towards people, then towards walls.
    pub(super) fn sweep_fields(&mut self) {
        let mut s = std::mem::take(&mut self.sweep);
        let first = s.field.is_empty();
        // A new round at most twice a second, even on a map small enough to flood at once.
        if !s.busy && !s.walls && !first && self.tick % 10 != 1 {
            self.sweep = s;
            return;
        }
        if !s.busy {
            s.field.clear();
            s.field.resize(self.terrain.len(), UNREACHED);
            s.queue.clear();
            let seed = |c: usize, s: &mut Sweep| {
                if s.field[c] != 0 {
                    s.field[c] = 0;
                    s.queue.push_back(c as u32);
                }
            };
            if s.walls {
                (0..self.wall_hp.len()).filter(|&c| self.wall_hp[c] > 0.0).for_each(|c| seed(c, &mut s));
            } else {
                for q in self.civs.iter().map(|c| c.pos).chain(self.officers.iter().map(|o| o.pos)) {
                    let c = self.cell(q);
                    if self.walkable(c) {
                        seed(c, &mut s);
                    }
                }
            }
            s.busy = true;
        }
        let mut budget = if first { usize::MAX } else { (self.terrain.len() / 10).max(SWEEP_CELLS) };
        while budget > 0 {
            let Some(c) = s.queue.pop_front() else { break };
            budget -= 1;
            let next = s.field[c as usize] + 1;
            self.neighbors(c as usize, |_, b| self.walkable(b), |n| {
                if s.field[n] == UNREACHED {
                    s.field[n] = next;
                    s.queue.push_back(n as u32);
                }
            });
        }
        if s.queue.is_empty() {
            std::mem::swap(if s.walls { &mut self.to_wall } else { &mut self.prey }, &mut s.field);
            s.busy = false;
            // Walls only when there are any.
            s.walls = !s.walls && !self.zones.is_empty();
            if self.zones.is_empty() {
                self.to_wall.fill(UNREACHED);
            }
        }
        self.sweep = s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_hide_and_the_scared_run_away() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.outbreaks.clear();
        assert!(g.clear(p(60.0, 115.0), p(90.0, 115.0)));
        assert!(!g.clear(p(60.0, 115.0), p(160.0, 115.0)), "a building is in the way");
        g.civs = vec![Civ { pos: p(450.0, 300.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0 }];
        g.initial_civs = 1;
        g.start();
        g.spawn_zombie(p(430.0, 300.0));
        g.zombies[0].stun = 1e9;
        for _ in 0..40 {
            g.step();
        }
        assert!(g.civs[0].pos.dist(p(430.0, 300.0)) > 35.0);
    }
}
