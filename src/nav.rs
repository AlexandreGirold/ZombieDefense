//! How the living and the dead choose where to go.
//!
//! Far from their target everyone still reads one shared flow field, so the cost barely grows with the
//! horde. The chaos comes from what each one does locally: a zombie that sees someone runs at that
//! person, its cries pull in the ones around it, and the rest take their own lane and lurch. A civilian
//! runs from the zombies it can see, picking among eight directions.

use super::*;
use crate::map::{p, CELL, P};

/// Field sweeps are spread over several steps so no single frame pays for one.
const SWEEP_CELLS: usize = 40_000;
/// And the most: on the whole of Paris a field may be some seconds old, rather than the game slow.
const SWEEP_MOST: usize = 60_000;
/// Dearer than any real way: no flood steps there.
const SHUT: u32 = UNREACHED / 2;
/// Cells along the side of a bucket.
const SIDE: usize = (BUCKET / CELL) as usize;
/// Zombies in one 3 m cell before they start pushing each other out.
const CROWD: u8 = 4;
/// How many cells to each side a zombie looks when choosing where to walk in the street.
const LANE_PROBE: u32 = 6;
/// Crowds smaller than this are not worth starting threads for.
const THREADS_FROM: usize = 4000;
pub(super) const HALVE_FROM: usize = 30_000;
/// Walking distance to the closest person from which a zombie in a huge horde walks every third step.
pub(super) const FAR_ZOMBIE: f32 = 100.0;
/// The share of zombies that roam, and how far (metres) the nearest person must be for them to.
const ROAMERS: f32 = 0.5;
const ROAM_BEYOND: f32 = 45.0;

/// Stable noise in 0..1.
pub(super) fn noise(a: u64, b: u64) -> f32 {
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

/// Path costs: a step along the grid and across it, so distances come out close to real ones.
pub(super) const STRAIGHT: u32 = 10;
pub(super) const DIAGONAL: u32 = 14;

/// A walking distance in field units.
pub(super) fn steps(metres: f32) -> u32 {
    (metres / CELL * STRAIGHT as f32) as u32
}

/// Cheapest-first flood that can stop and carry on. A ring of lists, one per cost, replaces a heap.
#[derive(Clone, Default)]
struct Fill {
    ring: Vec<Vec<u32>>,
    at: u32,
    left: usize,
}

impl Fill {
    /// `extra` is the most a single step can cost on top of the distance.
    fn new(extra: u32) -> Fill {
        Fill { ring: vec![Vec::new(); (DIAGONAL + extra + 1) as usize], at: 0, left: 0 }
    }

    fn source(&mut self, field: &mut [u32], c: usize) {
        if field[c] != 0 {
            field[c] = 0;
            self.ring[0].push(c as u32);
            self.left += 1;
        }
    }
}

/// A long-range field, kept up only around those who read it and filled a slice at a time.
#[derive(Clone, Default)]
pub(super) struct Sweep {
    /// The round being filled, and the buckets it may enter.
    field: Vec<u32>,
    near: Vec<bool>,
    /// The buckets of the round in use.
    shown: Vec<bool>,
    fill: Fill,
    busy: bool,
    /// Cells per step.
    slice: usize,
    /// How many times further to look for those who found no way.
    widen: u32,
}

impl Game {
    pub(super) fn bucket_dims(&self) -> (usize, usize) {
        ((self.map.w / BUCKET) as usize + 1, (self.map.h / BUCKET) as usize + 1)
    }

    pub(super) fn bucket(&self, q: P) -> usize {
        let (w, h) = self.bucket_dims();
        ((q.y / BUCKET) as usize).min(h - 1) * w + ((q.x / BUCKET) as usize).min(w - 1)
    }

    /// Can `a` see `b`: no building, water or standing wall in between.
    pub(super) fn clear(&self, a: P, b: P) -> bool {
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
        // Only worth it if that person is about as close as the closest one, walls counted.
        let closest = self.prey[self.cell(z.pos)].saturating_add(steps(10.0));
        let in_range = |q: P| steps(z.pos.dist(q)) <= closest;
        if let Some(q) = self.spot_prey(z.pos, seed).filter(|&q| in_range(q)) {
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
            if let Some(q) = heard.filter(|&q| in_range(q)) {
                // Heard, not seen: no shout of their own, so a cry cannot echo for ever.
                (z.prey, z.lock) = (q, 0.5);
            }
        }
    }

    /// How many threads are worth it for a crowd of `n`.
    pub(super) fn cores(&self, n: usize) -> usize {
        if cfg!(target_arch = "wasm32") || n < THREADS_FROM { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get().min(8)) }
    }

    /// Every walking zombie takes its step. Each one only reads the world and writes itself, so a big
    /// horde is shared between the processor's cores (a browser has just the one).
    pub(super) fn walk_all(&self, zombies: &mut [Zombie], speeds: &[f32]) {
        let walk = |first: usize, part: &mut [Zombie]| {
            for (z, &speed) in part.iter_mut().zip(&speeds[first..]) {
                if !speed.is_nan() {
                    let ordered = self.horde.as_ref().and_then(|h| h.rallies.get((z.rally as usize).wrapping_sub(1))?.as_ref());
                    self.lurch(z, z.roll.to_bits() as u64, ordered.map_or(&self.prey, |r| &r.field), speed);
                }
            }
        };
        let cores = self.cores(zombies.len());
        if cores == 1 {
            return walk(0, zombies);
        }
        let share = zombies.len().div_ceil(cores);
        std::thread::scope(|s| {
            let walk = &walk;
            for (i, part) in zombies.chunks_mut(share).enumerate() {
                s.spawn(move || walk(i * share, part));
            }
        });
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
                    let cost = if n.abs_diff(c) == 1 || n.abs_diff(c) == self.gw { STRAIGHT } else { DIAGONAL };
                    // How far off the shortest way this step is.
                    let detour = (field[n] + cost).saturating_sub(field[c]) as f32 / STRAIGHT as f32;
                    let v = noise(seed ^ mood, n as u64) + 0.25 * self.zombies_at[n] as f32 + detour;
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
        let mut want = unit(target.x + z.off.x - z.pos.x, target.y + z.off.y - z.pos.y);
        // Some have a mind of their own while nobody is near: they drift down side streets and
        // only loosely the right way, which makes the stragglers and the side groups.
        if !chasing && sure && field[c] > steps(ROAM_BEYOND) && noise(seed, 21) < ROAMERS {
            // In bouts of a few seconds, so that even a lone one gets there in the end. It only
            // roams while other zombies are about.
            let bout = (self.tick + seed % 997) / 80;
            if noise(seed ^ bout, 23) < 0.75 && self.neighbourhood(c) > 1 {
                let a = noise(seed ^ bout, 22) * std::f32::consts::TAU;
                let own = p(a.cos(), a.sin());
                if self.walkable(self.cell(p(z.pos.x + own.x * 2.0 * CELL, z.pos.y + own.y * 2.0 * CELL))) {
                    want = unit(own.x + want.x * 0.5, own.y + want.y * 0.5);
                }
            }
        }
        // Following the field alone, everyone ends up hugging the same shortest path. So each takes
        // its own place across the width of the street, most near the middle and a few at the edges.
        if !chasing && sure {
            let side = p(-want.y, want.x);
            let room = |s: f32| (1..=LANE_PROBE).take_while(|&k| self.walkable(self.cell(p(z.pos.x + side.x * s * k as f32 * CELL, z.pos.y + side.y * s * k as f32 * CELL)))).count() as f32;
            let (left, right) = (room(1.0), room(-1.0));
            if left + right > 0.0 {
                let slow = (self.tick + seed * 13) / 120;
                let place = 0.5 * (noise(seed, 11) + noise(seed ^ slow, 12));
                // Sideways drift, stronger the further from its place.
                let pull = ((place - (right + 0.5) / (left + right + 1.0)) * 3.0).clamp(-1.0, 1.0);
                want = unit(want.x + side.x * pull, want.y + side.y * pull);
            }
        }
        // Shoved out of a crowd, towards whichever side has the most room.
        let crowd = self.zombies_at[c];
        if crowd > CROWD {
            let mut room = None;
            let mut least = f32::MAX;
            self.neighbors(c, pass, |n| {
                let v = self.zombies_at[n] as f32 + noise(seed ^ self.tick, n as u64);
                if v < least {
                    (room, least) = (Some(n), v);
                }
            });
            if let Some(n) = room {
                let q = self.center(n);
                let away = unit(q.x - z.pos.x, q.y - z.pos.y);
                let push = ((crowd - CROWD) as f32 * 0.4).min(2.0);
                want = unit(want.x + away.x * push, want.y + away.y * push);
            }
        }
        // Heading has momentum and sways from side to side.
        let phase = self.time * (2.0 + 3.0 * noise(seed, 1)) + 6.3 * noise(seed, 2);
        // A quick stagger on top of a slow drift: the horde frays at its edges instead of queueing.
        let drift = noise(seed, (self.tick + seed * 7) / 40) - 0.5;
        let sway = if sure { self.tune.zombie_wander * (phase.sin() + 2.5 * drift) } else { 0.0 };
        z.dir = unit(z.dir.x * 0.6 + (want.x - want.y * sway) * 0.4, z.dir.y * 0.6 + (want.y + want.x * sway) * 0.4);
        let step = speed * DT;
        let next = p(z.pos.x + z.dir.x * step, z.pos.y + z.dir.y * step);
        let n = self.cell(next);
        // A long step must not jump a wall.
        let half = self.cell(p(z.pos.x + z.dir.x * step * 0.5, z.pos.y + z.dir.y * step * 0.5));
        if (n == c || self.walkable(n)) && (step <= CELL || half == c || self.walkable(half)) {
            z.pos = self.clamp(next);
        } else {
            z.dir = want;
            z.pos = self.advance(z.pos, target, step.min(CELL), pass);
        }
    }

    /// Zombies in this cell and the four next to it, itself included.
    fn neighbourhood(&self, c: usize) -> u32 {
        [c, c.wrapping_sub(1), c + 1, c.wrapping_sub(self.gw), c + self.gw].iter().filter_map(|&n| self.zombies_at.get(n)).map(|&v| v as u32).sum()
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
        for h in self.fires(civ.pos) {
            // A fire pushes like a zombie at its edge.
            let (dx, dy) = (civ.pos.x - h.at.x, civ.pos.y - h.at.y);
            let d = (dx.hypot(dy) - h.radius).max(1.0);
            let w = 1.0 / ((d * d + 4.0) * dx.hypot(dy).max(1.0)) * d;
            (x, y, n) = (x + dx * w, y + dy * w, n + 1);
        }
        if n == 0 && (civ.dir.x != 0.0 || civ.dir.y != 0.0) {
            return civ.dir;
        }
        let away = unit(x, y);
        let c = self.cell(civ.pos);
        let turn = noise(seed, 7);
        let mut best = civ.dir;
        let mut best_v = f32::MIN;
        for k in 0..8 {
            let a = (k as f32 + turn) * std::f32::consts::FRAC_PI_4;
            let d = p(a.cos(), a.sin());
            let open = [4.0, 8.0, 14.0, 22.0].iter().take_while(|&&r| self.civ_step(c, self.cell(p(civ.pos.x + d.x * r, civ.pos.y + d.y * r)))).count();
            let v = 4.0 * (d.x * away.x + d.y * away.y) + open as f32 + 0.8 * (d.x * civ.dir.x + d.y * civ.dir.y) + 1.5 * noise(seed ^ self.tick, k as u64);
            if v > best_v {
                (best, best_v) = (d, v);
            }
        }
        best
    }

    /// One panicked step.
    /// True if a standing wall was in the way.
    pub(super) fn flee(&self, civ: &mut Civ, i: u64, speed: f32) -> bool {
        let mut walled = false;
        let c = self.cell(civ.pos);
        if (self.tick + i) % 8 == 0 || civ.dir.x == 0.0 && civ.dir.y == 0.0 {
            civ.dir = self.escape(civ, i);
            // Nobody in sight: keep running, veering now and then.
            let turn = noise(i, self.tick) * 2.0 - 1.0;
            civ.dir = unit(civ.dir.x - civ.dir.y * 0.3 * turn, civ.dir.y + civ.dir.x * 0.3 * turn);
        }
        for attempt in 0..6 {
            let next = self.clamp(p(civ.pos.x + civ.dir.x * speed * DT, civ.pos.y + civ.dir.y * speed * DT));
            let n = self.cell(next);
            if next.dist(civ.pos) > 0.01 && (n == c || self.civ_step(c, n)) {
                civ.pos = next;
                return walled;
            }
            walled |= self.wall_hp[n] > 0.0;
            // Blocked: think again, then try anything.
            civ.dir = if attempt == 0 {
                self.escape(civ, i ^ self.tick)
            } else {
                let a = noise(i ^ self.tick, attempt) * std::f32::consts::TAU;
                p(a.cos(), a.sin())
            };
        }
        walled
    }

    /// The way away from a zombie within twice the panic radius, seen or not; zero if there is none.
    pub(super) fn wary(&self, at: P) -> P {
        let mut away = p(0.0, 0.0);
        self.zombies_near(at, 2.0 * self.tune.civ_panic_radius, |i, _| {
            let z = self.zombies[i].pos;
            away = unit(at.x - z.x, at.y - z.y);
            false
        });
        away
    }

    /// Burning ground whose edge is within the panic radius.
    fn fires(&self, at: P) -> impl Iterator<Item = &Hazard> {
        self.hazards.iter().filter(move |h| matches!(h.effect, Effect::Fire(..)) && h.at.dist(at) <= h.radius + self.tune.civ_panic_radius)
    }

    /// Is a zombie close enough, and in view, or a fire close enough, to set off panic? Returns where.
    pub(super) fn scare(&self, at: P) -> Option<P> {
        if let Some(h) = self.fires(at).next() {
            return Some(h.at);
        }
        let (mut seen, mut looks) = (None, 0);
        self.zombies_near(at, self.tune.civ_panic_radius, |i, _| {
            let z = self.zombies[i].pos;
            if self.clear(at, z) {
                seen = Some(z);
            }
            // A few glances: a crowd behind a wall is not worth checking one by one.
            looks += 1;
            seen.is_none() && looks < 24
        });
        seen
    }

    /// Runs `fill` for up to `budget` cells; true once nothing is left. `pass(from, to)` is
    /// evaluated walking away from the sources.
    fn run_fill(&self, fill: &mut Fill, field: &mut [u32], mut budget: usize, limit: u32, pass: impl Fn(usize, usize) -> bool, extra: impl Fn(usize) -> u32) -> bool {
        let ring = fill.ring.len() as u32;
        while budget > 0 && fill.left > 0 {
            let Some(c) = fill.ring[(fill.at % ring) as usize].pop() else {
                fill.at += 1;
                continue;
            };
            fill.left -= 1;
            let c = c as usize;
            if field[c] != fill.at {
                continue;
            }
            budget -= 1;
            self.neighbors(c, &pass, |n| {
                let straight = n.abs_diff(c) == 1 || n.abs_diff(c) == self.gw;
                let d = fill.at + if straight { STRAIGHT } else { DIAGONAL };
                // Most neighbours are closer already: what they cost need not be looked up.
                if d < field[n] {
                    let d = d + extra(n);
                    if d < field[n] && d <= limit {
                        field[n] = d;
                        fill.ring[(d % ring) as usize].push(n as u32);
                        fill.left += 1;
                    }
                }
            });
        }
        fill.left == 0
    }

    /// Multi-source walking distances, all in one go.
    pub(super) fn flood(&mut self, field: &mut [u32], sources: impl Iterator<Item = usize>, limit: u32, pass: impl Fn(&Game, usize, usize) -> bool) {
        field.fill(UNREACHED);
        let mut fill = Fill::new(0);
        sources.for_each(|c| fill.source(field, c));
        self.run_fill(&mut fill, field, usize::MAX, limit, |a, b| pass(self, a, b), |_| 0);
    }

    /// `flood` where standing walls only make the way longer.
    pub(super) fn flood_through_walls(&mut self, field: &mut [u32], sources: impl Iterator<Item = usize>, pass: impl Fn(&Game, usize) -> bool) {
        field.fill(UNREACHED);
        let mut fill = Fill::new(self.max_barrier());
        sources.for_each(|c| fill.source(field, c));
        self.run_fill(&mut fill, field, usize::MAX, UNREACHED - 1, |_, b| pass(self, b), |n| self.barrier(n));
    }

    fn max_barrier(&self) -> u32 {
        steps(self.tune.zombie_gate_cost.max(self.tune.zombie_wall_cost).clamp(0.0, 1000.0))
    }

    /// What getting through a cell costs on top of walking it: nothing unless a wall or gate stands there.
    fn barrier(&self, c: usize) -> u32 {
        if self.wall_hp[c] <= 0.0 {
            0
        } else if self.gate[c] {
            steps(self.tune.zombie_gate_cost.clamp(0.0, 1000.0))
        } else {
            steps(self.tune.zombie_wall_cost.clamp(0.0, 1000.0))
        }
    }

    /// The standing wall or gate that is a zombie's next step from `c` towards the closest person,
    /// if no open way is as short. `field` was flooded through the walls over cells that `pass`.
    pub(super) fn in_the_way(&self, c: usize, field: &[u32], pass: impl Fn(usize) -> bool) -> Option<usize> {
        let (here, w, hp) = (field[c], self.gw, &self.wall_hp);
        // Nearly every zombie has no wall beside it: that is quicker to see than the field.
        let open = |r: usize| hp.get(r.wrapping_sub(1)..r + 2).is_some_and(|row| row.iter().all(|&h| h <= 0.0));
        if here == UNREACHED || open(c.wrapping_sub(w)) && open(c) && open(c + w) {
            return None;
        }
        let (mut open, mut blocked) = (false, None);
        self.neighbors(c, |_, b| pass(b), |n| {
            let straight = n.abs_diff(c) == 1 || n.abs_diff(c) == self.gw;
            if field[n].saturating_add(if straight { STRAIGHT } else { DIAGONAL } + self.barrier(c)) <= here {
                // Slipping diagonally between two wall cells takes a bite out of one of them.
                let corners = [n / self.gw * self.gw + c % self.gw, c / self.gw * self.gw + n % self.gw];
                if self.wall_hp[n] > 0.0 {
                    blocked = Some(n);
                } else if !straight && corners.iter().all(|&k| self.wall_hp[k] > 0.0) {
                    blocked = Some(corners[0]);
                } else {
                    open = true;
                }
            }
        });
        blocked.filter(|_| !open)
    }

    /// The bucket of a cell.
    fn tile(&self, c: usize) -> usize {
        c / self.gw / SIDE * self.bucket_dims().0 + c % self.gw / SIDE
    }

    /// Carries values from bucket to bucket, `better(mine, my neighbour's)`: once from the first
    /// bucket on and once from the last one back.
    fn spread(&self, v: &mut [u32], better: impl Fn(u32, u32) -> u32) {
        let w = self.bucket_dims().0;
        for _ in 0..2 {
            for i in 0..v.len() {
                let mut best = v[i];
                if i % w > 0 {
                    best = better(best, v[i - 1]);
                }
                if i >= w {
                    for n in i - w - (i % w > 0) as usize..=i - w + ((i + 1) % w > 0) as usize {
                        best = better(best, v[n]);
                    }
                }
                v[i] = best;
            }
            v.reverse();
        }
    }

    /// The buckets a flood from `to` has to enter for everyone of `who` to find the way to the nearest:
    /// those not too far out of the way. `now` is the field they read today.
    fn surroundings(&self, who: &[P], to: &[usize], now: &[u32], widen: u32) -> Vec<bool> {
        let (w, h) = self.bucket_dims();
        // Buckets to the nearest target, as the crow flies.
        let mut far = vec![9999; w * h];
        to.iter().for_each(|&c| far[self.tile(c)] = 0);
        self.spread(&mut far, |a, b| a.min(b + 1));
        // How long a way through this bucket may be, counted from its nearest reader.
        let mut reach = vec![0; w * h];
        for &q in who {
            let c = self.cell(q);
            let t = self.tile(c);
            let straight = 2 * (far[t] + 1);
            let way = if now[c] == UNREACHED { straight * widen } else { straight.max(now[c] / (STRAIGHT * SIDE as u32)) };
            reach[t] = reach[t].max(way + 1);
        }
        self.spread(&mut reach, |a, b| a.max(b.saturating_sub(1)));
        reach.iter().zip(&far).map(|(r, f)| r > f).collect()
    }

    /// Forgets the distances in these buckets.
    fn wipe(&self, field: &mut [u32], near: &[bool]) {
        let w = self.bucket_dims().0;
        for t in (0..near.len()).filter(|&t| near[t]) {
            let (x, y) = (t % w * SIDE, t / w * SIDE);
            for y in y..(y + SIDE).min(self.gh) {
                field[y * self.gw + x.min(self.gw)..y * self.gw + (x + SIDE).min(self.gw)].fill(UNREACHED);
            }
        }
    }

    /// A slice of the field `out` that leads each of `who` to the nearest of `to`. `start` begins a new
    /// round, `all` finishes it at once. If nobody finds a way, look `everywhere`.
    fn sweep(&self, s: &mut Sweep, out: &mut Vec<u32>, start: bool, all: bool, everywhere: bool, who: &[P], to: impl Fn() -> Vec<usize>, pass: impl Fn(usize) -> bool, extra: impl Fn(usize) -> u32) {
        if !s.busy && start && !who.is_empty() {
            s.busy = true;
            let n = self.terrain.len();
            for f in [&mut s.field, &mut *out] {
                if f.len() != n {
                    *f = vec![UNREACHED; n];
                }
            }
            self.wipe(&mut s.field, &s.near);
            let to = to();
            s.near = self.surroundings(who, &to, out, s.widen.max(1));
            // A round is spread over most of its second.
            s.slice = (s.near.iter().filter(|&&n| n).count() * SIDE * SIDE / 36).clamp(SWEEP_CELLS, SWEEP_MOST);
            s.fill = Fill::new(self.max_barrier());
            to.into_iter().filter(|&c| s.near[self.tile(c)]).for_each(|c| s.fill.source(&mut s.field, c));
        }
        if s.busy {
            let (near, budget) = (&s.near, if all { usize::MAX } else { s.slice });
            // The cost is charged when the flood steps into a wall.
            if self.run_fill(&mut s.fill, &mut s.field, budget, SHUT - 1, |_, b| pass(b), |n| if near[self.tile(n)] { extra(n) } else { SHUT }) {
                std::mem::swap(out, &mut s.field);
                std::mem::swap(&mut s.near, &mut s.shown);
                s.busy = false;
                let lost = who.iter().filter(|&&q| out[self.cell(q)] == UNREACHED).count();
                let most = if everywhere && lost == who.len() { 256 } else { 16 };
                s.widen = if lost > 0 && s.widen < most { s.widen.max(1) * 4 } else { 1 };
            }
        }
    }

    fn people_cells(&self) -> Vec<usize> {
        self.civs.iter().map(|c| c.pos).chain(self.officers.iter().map(|o| o.pos)).map(|q| self.cell(q)).filter(|&c| self.walkable(c)).collect()
    }

    /// Advances the long-range field towards people, sheltered or not: walls only make the way
    /// longer. A new round starts once a second and takes a slice of each step.
    pub(super) fn sweep_fields(&mut self) {
        // The first step of a battle does everything, so nobody starts without a direction.
        let first = self.tick <= 1;
        let who: Vec<P> = self.zombies.iter().map(|z| z.pos).collect();
        let (mut s, mut field) = (std::mem::take(&mut self.sweep), std::mem::take(&mut self.prey));
        self.sweep(&mut s, &mut field, first || self.tick % 20 == 1, first, true, &who, || self.people_cells(), |b| self.open_terrain(b), |n| self.barrier(n));
        (self.sweep, self.prey) = (s, field);
    }

    /// The swimmers' field: a new round every 2 s.
    pub(super) fn update_swim(&mut self) {
        let who: Vec<P> = self.zombies.iter().filter(|z| z.kind == Mutant::Swimmer).map(|z| z.pos).collect();
        let (mut s, mut field) = (std::mem::take(&mut self.swim_sweep), std::mem::take(&mut self.swim));
        self.sweep(&mut s, &mut field, self.tick % 40 == 8, false, true, &who, || self.people_cells(), |b| self.swim_open(b), |n| self.barrier(n));
        (self.swim_sweep, self.swim) = (s, field);
    }

    /// The way to the horde, for officers who go after it. Those shut in a zone with no gate find none.
    pub(super) fn sweep_horde(&mut self) {
        let who: Vec<P> = self.officers.iter().filter(|o| self.hunts(o.station)).map(|o| o.pos).collect();
        let (mut s, mut field) = (std::mem::take(&mut self.horde_sweep), std::mem::take(&mut self.to_horde));
        let zombies = || self.zombies.iter().map(|z| self.cell(z.pos)).filter(|&c| self.officer_open(c)).collect();
        self.sweep(&mut s, &mut field, self.tick % 20 == 13, false, false, &who, zombies, |b| self.officer_open(b), |_| 0);
        (self.horde_sweep, self.to_horde) = (s, field);
    }

    /// The way back into the zones, for police told to guard again while outside.
    pub(super) fn sweep_home(&mut self) {
        let stray = |o: &&Officer| o.station > 0 && o.station < loadout::MILITIA && !self.hunts(o.station) && self.inside[self.cell(o.pos)] == 0;
        let who: Vec<P> = self.officers.iter().filter(stray).map(|o| o.pos).collect();
        let (mut s, mut field) = (std::mem::take(&mut self.home_sweep), std::mem::take(&mut self.to_home));
        let zones = || (0..self.inside.len()).filter(|&c| self.inside[c] > 0 && self.walkable(c)).collect();
        self.sweep(&mut s, &mut field, self.tick % 20 == 3, false, true, &who, zones, |b| self.officer_open(b), |_| 0);
        (self.home_sweep, self.to_home) = (s, field);
    }

    /// Calm people with nothing to do amble about, and stand still half of the time.
    pub(super) fn wander(&self, civ: &mut Civ, i: u64, speed: f32) {
        let mood = (self.tick + i * 7) / 60;
        if noise(i, mood) < 0.5 {
            return;
        }
        let a = noise(i ^ 0x5555, mood) * std::f32::consts::TAU;
        let next = p(civ.pos.x + a.cos() * speed * DT, civ.pos.y + a.sin() * speed * DT);
        let (c, n) = (self.cell(civ.pos), self.cell(next));
        if n == c || self.walkable(n) {
            civ.pos = self.clamp(next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Floods kept near the zombies find the same way as a flood of the whole city.
    #[test]
    fn nearby_floods_find_the_shortest_way() {
        let (map, _) = crate::load_map("paris").unwrap();
        let mut g = crate::fresh_game(map, 2, 11);
        g.start();
        (0..200).for_each(|_| g.step());
        let mut full = vec![UNREACHED; g.terrain.len()];
        g.flood_through_walls(&mut full, g.people_cells().into_iter(), |g, b| g.open_terrain(b));
        (g.sweep, g.tick) = (Default::default(), 1);
        g.sweep_fields();
        let ways: Vec<(u32, u32)> = g.zombies.iter().map(|z| g.cell(z.pos)).map(|c| (g.prey[c], full[c])).collect();
        let same = ways.iter().filter(|w| w.0 == w.1).count();
        assert!(ways.iter().all(|w| w.0 >= w.1) && same * 100 >= ways.len() * 99, "{same} of {}", ways.len());
    }

    /// Someone just across the river, by a bridge 280 m away: found after a round or two of looking further.
    #[test]
    fn a_long_way_round_is_found() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.outbreaks.clear();
        g.civs = vec![Civ { pos: p(340.0, 20.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        g.start();
        g.spawn_zombie(p(260.0, 20.0));
        g.zombies[0].stun = 1e9;
        let c = g.cell(g.zombies[0].pos);
        g.step();
        assert_eq!(g.prey[c], UNREACHED, "not within the first look");
        (0..60).for_each(|_| g.step());
        assert!(g.prey[c] > steps(500.0) && g.prey[c] < steps(800.0), "{}", g.prey[c]);
        (0..100).for_each(|_| g.step());
        assert!(g.prey[c] != UNREACHED, "and not lost again");
    }

    /// The corridor's straight line passes well away from the only bridge, so the walk along the
    /// streets leaves the strip on the way.
    #[test]
    fn a_long_corridor_over_a_bridge_delivers_people() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.outbreaks.clear();
        g.add_wall(vec![p(420.0, 270.0), p(480.0, 270.0), p(480.0, 330.0), p(420.0, 330.0)], true).unwrap();
        g.add_gate(p(420.0, 300.0)).unwrap();
        g.add_goal(Order::Corridor, p(60.0, 560.0), p(420.0, 300.0)).unwrap();
        g.civs = (0..20).map(|i| Civ { pos: p(50.0 + i as f32, 550.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }).collect();
        g.initial_civs = 20;
        g.start();
        g.spawn_zombie(p(20.0, 20.0));
        g.zombies[0].stun = 1e9;
        for _ in 0..(90.0 / DT) as usize {
            g.step();
        }
        let inside = g.civs.iter().filter(|c| g.inside[g.cell(c.pos)] > 0).count();
        assert_eq!(inside, 20, "arrived");
    }

    #[test]
    fn the_swimmer_field_arrives_within_two_seconds() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.outbreaks.clear();
        g.civs = vec![Civ { pos: p(450.0, 300.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        g.start();
        g.spawn_zombie(p(20.0, 20.0));
        (g.zombies[0].kind, g.zombies[0].stun) = (Mutant::Swimmer, 1e9);
        let c = g.cell(p(430.0, 300.0));
        for _ in 0..40 {
            g.step();
        }
        assert!(g.swim[c] < UNREACHED);
    }

    #[test]
    fn walls_hide_and_the_scared_run_away() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.outbreaks.clear();
        assert!(g.clear(p(60.0, 115.0), p(90.0, 115.0)));
        assert!(!g.clear(p(60.0, 115.0), p(160.0, 115.0)), "a building is in the way");
        g.civs = vec![Civ { pos: p(450.0, 300.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        g.start();
        g.spawn_zombie(p(430.0, 300.0));
        g.zombies[0].stun = 1e9;
        for _ in 0..40 {
            g.step();
        }
        assert!(g.civs[0].pos.dist(p(430.0, 300.0)) > 35.0);
    }

    #[test]
    fn a_hole_in_a_diagonal_wall_is_used() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.outbreaks.clear();
        g.add_wall(vec![p(130.0, 300.0), p(190.0, 360.0), p(130.0, 420.0), p(70.0, 360.0)], true).unwrap();
        g.wall_hp.iter_mut().for_each(|h| *h = h.min(5.0));
        g.civs = vec![Civ { pos: p(130.0, 360.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        (g.tune.civ_calm_speed, g.tune.civ_panic_speed) = (0.0, 0.0);
        g.start();
        for (x, y) in [(70.0, 300.0), (190.0, 300.0), (70.0, 420.0), (190.0, 420.0)] {
            g.spawn_zombie(p(x, y));
            let mut h = g.clone();
            g.zombies.clear();
            for _ in 0..400 {
                h.step();
            }
            assert!(h.civs.is_empty(), "stuck at {:?}", h.zombies.iter().map(|z| (z.pos.x, z.pos.y)).collect::<Vec<_>>());
        }
    }

    #[test]
    fn gates_are_attacked_before_walls() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.outbreaks.clear();
        let square = vec![p(60.0, 300.0), p(120.0, 300.0), p(120.0, 360.0), p(60.0, 360.0)];
        g.add_wall(square, true).unwrap();
        g.add_gate(p(120.0, 330.0)).unwrap();
        g.civs = vec![Civ { pos: p(90.0, 330.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        g.start();
        // West of the zone: the wall is right there, the gate is on the far side.
        g.spawn_zombie(p(45.0, 330.0));
        let hp = |g: &Game, gate: bool| (0..g.wall_hp.len()).filter(|&c| g.gate[c] == gate).map(|c| g.wall_hp[c]).sum::<f32>();
        let (gate, wall) = (hp(&g, true), hp(&g, false));
        for _ in 0..200 {
            g.step();
        }
        assert!(hp(&g, true) < gate && hp(&g, false) == wall);
    }

    #[test]
    fn people_flee_a_breached_zone_to_another() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.outbreaks.clear();
        for x in [60.0, 420.0] {
            g.add_wall(vec![p(x, 270.0), p(x + 60.0, 270.0), p(x + 60.0, 330.0), p(x, 330.0)], true).unwrap();
        }
        g.add_gate(p(120.0, 300.0)).unwrap();
        g.add_gate(p(420.0, 300.0)).unwrap();
        g.civs = (0..30).map(|i| Civ { pos: p(75.0 + (i % 6) as f32 * 5.0, 285.0 + (i / 6) as f32 * 6.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }).collect();
        g.initial_civs = 30;
        g.tune.die_out_count = 0;
        g.start();
        g.spawn_zombie(p(20.0, 20.0));
        g.zombies[0].stun = 1e9;
        let c = g.cell(p(60.0, 300.0));
        g.breach(c);
        g.walls_changed();
        for _ in 0..(60.0 / DT) as usize {
            g.step();
        }
        let there = g.civs.iter().filter(|c| c.pos.x > 420.0 && g.inside[g.cell(c.pos)] > 0).count();
        assert!(there >= 27, "{there} of 30");
    }

    /// A gate in a slanted wall lets the whole crowd through.
    #[test]
    fn a_slanted_gate_lets_everyone_in() {
        for dy in [15.0, 30.0, 45.0, 60.0, 90.0] {
            let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
            g.outbreaks.clear();
            let (a, b) = (p(420.0, 270.0), p(420.0 + dy, 370.0));
            g.add_wall(vec![a, p(520.0, 270.0), p(520.0, 370.0), b], true).unwrap();
            if (1..20).all(|k| g.add_gate(p(a.x + dy * k as f32 / 20.0, a.y + 5.0 * k as f32)).is_err()) {
                continue;
            }
            g.civs = (0..20).map(|i| Civ { pos: p(380.0 + (i % 5) as f32, 310.0 + i as f32), off: p((i as f32 / 20.0) - 0.5, ((i * 7 % 20) as f32 / 20.0) - 0.5), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }).collect();
            g.initial_civs = 20;
            g.tune.die_out_count = 0;
            g.add_goal(Order::Corridor, p(385.0, 320.0), p(470.0, 320.0)).unwrap();
            g.start();
            g.spawn_zombie(p(20.0, 20.0));
            g.zombies[0].stun = 1e9;
            for _ in 0..(40.0 / DT) as usize {
                g.stalled = 0.0;
                g.step();
            }
            let inside = g.civs.iter().filter(|c| g.inside[g.cell(c.pos)] > 0).count();
            assert_eq!(inside, 20, "slant {dy}");
        }
    }

    /// People brought in by a corridor move on into the zone and leave the gate free.
    #[test]
    fn arrivals_spread_out_and_clear_the_gate() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.outbreaks.clear();
        g.add_wall(vec![p(420.0, 250.0), p(540.0, 250.0), p(540.0, 350.0), p(420.0, 350.0)], true).unwrap();
        g.add_gate(p(420.0, 300.0)).unwrap();
        g.add_goal(Order::Corridor, p(370.0, 300.0), p(430.0, 300.0)).unwrap();
        g.civs = (0..200).map(|i| Civ { pos: p(360.0 + (i % 10) as f32, 290.0 + (i / 10) as f32), off: p((i as f32 / 200.0) - 0.5, ((i * 7 % 200) as f32 / 200.0) - 0.5), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }).collect();
        g.initial_civs = 200;
        g.tune.die_out_count = 0;
        g.start();
        g.spawn_zombie(p(20.0, 20.0));
        g.zombies[0].stun = 1e9;
        for _ in 0..(60.0 / DT) as usize {
            g.stalled = 0.0;
            g.step();
        }
        let inside: Vec<P> = g.civs.iter().map(|c| c.pos).filter(|&q| g.inside[g.cell(q)] > 0).collect();
        assert_eq!(inside.len(), 200);
        let near = inside.iter().filter(|q| q.dist(p(430.0, 300.0)) < 9.0).count();
        assert!(near < 30, "{near} still by the gate");
    }
}
