//! How civilians move.

use super::*;

const CALM_STRIDE: u64 = 4;
/// And for those with no zombie anywhere near.
const FAR_STRIDE: u64 = 16;
/// Side of a square of `Near`, metres. A zombie this close or closer is never missed.
const NEAR: f32 = 90.0;

/// Which parts of the city have a zombie in or next to them.
pub(super) struct Near {
    wide: usize,
    squares: Vec<bool>,
}

impl Near {
    pub(super) fn at(&self, q: P) -> bool {
        self.squares.get((q.y / NEAR) as usize * self.wide + (q.x / NEAR) as usize).copied().unwrap_or(true)
    }
}

impl Game {
    /// Step from `pos` towards `target` (at most `dist` metres), staying on cells allowed by `pass`.
    pub(super) fn advance(&self, pos: P, target: P, dist: f32, pass: impl Fn(usize, usize) -> bool) -> P {
        let from = self.cell(pos);
        let try_to = |t: P| -> Option<P> {
            let d = pos.dist(t);
            if d < 0.01 {
                return None;
            }
            let k = (dist / d).min(1.0);
            let q = p(pos.x + (t.x - pos.x) * k, pos.y + (t.y - pos.y) * k);
            let c = self.cell(q);
            (c == from || pass(from, c)).then_some(q)
        };
        try_to(target).or_else(|| try_to(self.center(from))).unwrap_or(pos)
    }

    /// Neighbour with the lowest field value (or highest, for fleeing).
    pub(super) fn downhill(&self, c: usize, field: &[u32], uphill: bool, pass: impl Fn(usize, usize) -> bool) -> Option<usize> {
        let mut best = None;
        let mut best_v = field[c];
        self.neighbors(c, pass, |n| {
            let v = field[n];
            if if uphill { v > best_v } else { v < best_v } {
                best_v = v;
                best = Some(n);
            }
        });
        best
    }

    pub(super) fn near_zombies(&self) -> Near {
        let (wide, high) = ((self.map.w / NEAR) as usize + 1, (self.map.h / NEAR) as usize + 1);
        let mut squares = vec![false; wide * high];
        // The list is kept in place order, so most share their square with the one before.
        let mut last = None;
        for z in &self.zombies {
            let (x, y) = (((z.pos.x / NEAR) as usize).min(wide - 1), ((z.pos.y / NEAR) as usize).min(high - 1));
            if last.replace((x, y)) == Some((x, y)) {
                continue;
            }
            for row in y.saturating_sub(1)..(y + 2).min(high) {
                squares[row * wide + x.saturating_sub(1)..row * wide + (x + 2).min(wide)].fill(true);
            }
        }
        Near { wide, squares }
    }

    pub(super) fn move_civs(&mut self) {
        let mut civs = std::mem::take(&mut self.civs);
        let broadcast = self.specials.iter().any(|s| s.active && s.ability == Ability::Broadcast);
        let near = self.near_zombies();
        // Like the zombies, each one only reads the world and writes itself, so a big crowd is shared
        // between the processor's cores (a browser has just the one).
        let walk = |first: usize, part: &mut [Civ]| {
            for (i, civ) in part.iter_mut().enumerate() {
                self.move_civ(civ, first + i, broadcast, &near);
            }
        };
        let cores = self.cores(civs.len());
        if cores == 1 {
            walk(0, &mut civs);
        } else {
            let share = civs.len().div_ceil(cores);
            std::thread::scope(|s| {
                let walk = &walk;
                for (i, part) in civs.chunks_mut(share).enumerate() {
                    s.spawn(move || walk(i * share, part));
                }
            });
        }
        self.civs = civs;
    }

    fn move_civ(&self, civ: &mut Civ, i: usize, broadcast: bool, near: &Near) {
        let i = i as u64;
        // The calm with no order only stroll: one step in CALM_STRIDE, that much longer, lets a city's
        // worth of people cost little. Looking around (every eighth) still falls on their step.
        let calm = civ.panic == 0.0 && civ.goal == 0 && !(broadcast && self.coverage_by(Ability::Broadcast, civ.pos) > 0);
        let far = calm && self.hazards.is_empty() && !near.at(civ.pos);
        let every = if far { FAR_STRIDE } else if calm { CALM_STRIDE } else { 1 };
        if (self.tick + i) % every != 0 {
            return;
        }
        let stride = every as f32;
        let c = self.cell(civ.pos);
        if self.gassed(civ.pos) {
            return;
        }
        if let Some(q) = self.horde.as_ref().and_then(|h| h.pulled(civ.pos, i)) {
            civ.goal = 0;
            civ.pos = self.advance(civ.pos, q, self.tune.civ_calm_speed * 2.0 * stride * DT, |a, b| self.civ_step(a, b));
            return;
        }
        let sheltered = self.inside[c] > 0 && !self.zones[self.inside[c] as usize - 1].breached;
        // Looking around is staggered: each one checks every eighth step (0.4 s).
        if far {
            civ.dir = p(0.0, 0.0);
        } else if (self.tick + i) % 8 == 0 {
            if self.scare(civ.pos).is_some() {
                // A moment of shock the first time (panic above 4 means not moving yet).
                let shock = if civ.panic == 0.0 { civ.off.x.abs() * self.tune.civ_reaction } else { 0.0 };
                civ.panic = civ.panic.max(4.0 + shock);
            } else if civ.panic == 0.0 {
                // While calm, `dir` is the way away from danger sensed further off, or nothing.
                civ.dir = if sheltered { p(0.0, 0.0) } else { self.wary(civ.pos) };
            }
        }
        civ.panic = (civ.panic - DT).max(0.0);
        // Their zone is broken into: they make for another, not all at once, and a few the wrong way.
        let broken = self.inside[c] > 0 && !sheltered && self.to_gate[c] != UNREACHED;
        if broken && (self.tick + i) % 20 == 0 && nav::noise(i, self.tick / 20) < 0.35 {
            civ.goal = EVACUATING;
        }
        if civ.goal == EVACUATING {
            if sheltered || self.to_gate[c] == UNREACHED {
                civ.goal = 0;
            } else {
                civ.panic = civ.panic.max(4.0);
            }
        }
        let panicked = civ.panic > 0.0;
        let step = |a: usize, b: usize| self.civ_step(a, b);
        let mut target = None;
        // Some are quicker than others: with the default speeds about one in eight can outrun a slow zombie.
        let mut speed = if panicked { self.tune.civ_panic_speed * (0.85 + 0.26 * civ.off.y.abs()) } else { self.tune.civ_calm_speed * stride };
        if broken && panicked && nav::noise(i ^ 0x77, self.tick / 60) < 0.08 {
            self.flee(civ, i, speed);
            return;
        }
        if self.gate[c] && !self.zones[self.wall_zone[c] as usize].breached {
            // In the gateway: step through to the nearest ground inside. On a slanted wall the middle
            // of a gate has no inside neighbour, so people walking cell by cell stuck there.
            if let Some(q) = self.just_inside(c) {
                civ.pos = q;
                return;
            }
            // A standalone wall has no inside: they walk on as anywhere else.
        }
        if !sheltered && self.to_gate[c] != UNREACHED && self.coverage_by(Ability::Broadcast, civ.pos) > 0 {
            target = self.downhill(c, &self.to_gate, false, step);
            speed = 23.4;
        } else if !sheltered && panicked && self.to_gate[c] <= self.gate_reach(civ.goal) {
            let next = self.downhill(c, &self.to_gate, false, step);
            // Do not run towards the zombies to reach a gate.
            let threat = if next.is_some() && civ.goal != TO_GATE { self.scare(civ.pos) } else { None };
            target = next.filter(|&n| {
                threat.map_or(true, |z| {
                    let q = self.center(n);
                    (q.x - civ.pos.x) * (z.x - civ.pos.x) + (q.y - civ.pos.y) * (z.y - civ.pos.y) <= 0.0
                })
            });
        }
        if target.is_none() && panicked {
            if civ.panic <= 4.0 && self.flee(civ, i, speed) && !sheltered && self.to_gate[c] != UNREACHED && civ.goal != EVACUATING {
                civ.goal = TO_GATE;
            }
            return;
        }
        if panicked {
            // Panic breaks the formation.
            if civ.goal != EVACUATING && (civ.goal != TO_GATE || sheltered) {
                civ.goal = 0;
            }
        } else if target.is_none() {
            if civ.goal == TO_GATE {
                civ.goal = 0;
            }
            target = self.ordered(civ, c, sheltered);
            match target {
                Some(_) if self.goals.get((civ.goal as usize).wrapping_sub(1)).is_some_and(|g| g.order == Order::Corridor) => speed = self.tune.civ_panic_speed,
                Some(_) => {}
                None if self.goals.iter().any(|g| g.order == Order::Hold && civ.pos.dist(g.from) <= g.radius) => return,
                // A gate close by is worth walking to; everyone else just strolls.
                None if !sheltered && self.to_gate[c] <= steps(60.0) => {
                    // Not if that leads towards the danger.
                    target = self.downhill(c, &self.to_gate, false, step).filter(|&n| (self.center(n).x - civ.pos.x) * civ.dir.x + (self.center(n).y - civ.pos.y) * civ.dir.y >= 0.0);
                }
                None => {}
            }
            if target.is_none() {
                // Newcomers move off into the zone, each to their own depth, so the gate stays free.
                if sheltered && self.from_gate[c] < steps(6.0 + 48.0 * civ.off.x.abs()) {
                    self.settle(civ, i, c, speed);
                    return;
                }
                let next = self.clamp(p(civ.pos.x + civ.dir.x * speed * DT, civ.pos.y + civ.dir.y * speed * DT));
                let n = self.cell(next);
                if !sheltered && (civ.dir.x != 0.0 || civ.dir.y != 0.0) && (n == c || self.civ_step(c, n)) {
                    civ.pos = next;
                } else {
                    self.wander(civ, i, speed * 0.7);
                }
                return;
            }
        }
        if let Some(n) = target {
            let mut t = self.center(n);
            t.x += civ.off.x;
            t.y += civ.off.y;
            civ.pos = self.advance(civ.pos, t, speed * DT, step);
        }
    }

    /// How far a panicked person runs for a gate (SPEC part 7): 150 m, 500 m once a wall has stopped
    /// them. People out of a broken zone go on to the next however far it is.
    fn gate_reach(&self, goal: u16) -> u32 {
        match goal {
            EVACUATING => UNREACHED - 1,
            TO_GATE => steps(500.0),
            _ => steps(150.0),
        }
    }

    /// A step deeper into the zone, in whatever direction that does it.
    pub(super) fn settle(&self, civ: &mut Civ, i: u64, c: usize, speed: f32) {
        let first = nav::noise(i, self.tick / 40) * std::f32::consts::TAU;
        for k in 0..8 {
            // Turn by 135 degrees each time, which tries all eight headings.
            let a = first + k as f32 * std::f32::consts::TAU * 0.375;
            let (dx, dy) = (a.cos(), a.sin());
            let probe = self.cell(p(civ.pos.x + dx * CELL, civ.pos.y + dy * CELL));
            let next = p(civ.pos.x + dx * speed * DT, civ.pos.y + dy * speed * DT);
            let n = self.cell(next);
            if self.walkable(probe) && self.from_gate[probe] > self.from_gate[c] && (n == c || self.walkable(n)) {
                civ.pos = next;
                return;
            }
        }
        self.wander(civ, i, speed);
    }

    /// The closest open spot inside the zone whose gate is cell `c`.
    pub(super) fn just_inside(&self, c: usize) -> Option<P> {
        let (x, y) = ((c % self.gw) as isize, (c / self.gw) as isize);
        let zone = self.wall_zone[c] + 1;
        let mut best: Option<(isize, usize)> = None;
        for dy in -4..=4 {
            for dx in -4..=4 {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx as usize >= self.gw || ny as usize >= self.gh {
                    continue;
                }
                let n = ny as usize * self.gw + nx as usize;
                if self.inside[n] == zone && !self.gate[n] && self.walkable(n) && best.map_or(true, |b| dx * dx + dy * dy < b.0) {
                    best = Some((dx * dx + dy * dy, n));
                }
            }
        }
        best.map(|b| self.center(b.1))
    }

    /// The next cell for a calm person under a corridor or hold order. Once in, they stay with it until
    /// they get there or panic, even where the streets lead outside the drawn strip.
    pub(super) fn ordered(&self, civ: &mut Civ, c: usize, sheltered: bool) -> Option<usize> {
        // Orders never take people back out of a zone.
        // A corridor is over once you are in: kept up, it pulls arrivals back into a ring around its end.
        let may = |g: &Goal| !sheltered || g.order == Order::Hold && self.inside[self.cell(g.to)] == self.inside[c];
        let arrived = |g: &Goal, q: P| match g.order {
            Order::Corridor => q.dist(g.to) <= 6.0,
            Order::Hold => q.dist(g.from) <= g.radius,
        };
        if civ.goal == 0 {
            let takes = |g: &Goal| {
                may(g)
                    && !arrived(g, civ.pos)
                    && match g.order {
                        Order::Corridor => segment_dist(civ.pos, g.from, g.to) <= g.radius,
                        Order::Hold => civ.pos.dist(g.from) <= g.radius * 4.0,
                    }
            };
            // Corridors beat holds, and the newest order beats older ones.
            let newest = |order| self.goals.iter().rposition(|g| g.order == order && takes(g));
            civ.goal = newest(Order::Corridor).or_else(|| newest(Order::Hold)).map_or(civ.goal, |i| i as u16 + 1);
        }
        let g = self.goals.get((civ.goal as usize).wrapping_sub(1))?;
        let next = self.downhill(c, &g.field, false, |a, b| self.civ_step(a, b));
        if next.is_none() || !may(g) || arrived(g, civ.pos) {
            civ.goal = 0;
            return None;
        }
        next
    }
}
