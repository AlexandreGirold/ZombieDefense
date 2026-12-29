//! How zombies move, and the mutants.

use super::*;
use super::nav::{FAR_ZOMBIE, HALVE_FROM};

impl Game {
    /// Damage one biter does to a wall in a step.
    pub(super) fn wall_bite(&self) -> f32 {
        let gnaw = self.horde.as_ref().is_some_and(|h| h.has(horde::ZPerk::Gnaw));
        self.tune.bite_wall_dps * DT * if gnaw { 1.75 } else { 1.0 }
    }

    pub(super) fn move_zombies(&mut self) {
        let mut zombies = std::mem::take(&mut self.zombies);
        let mut broke = false;
        let mut biters = std::collections::BTreeMap::<usize, u8>::new();
        // In a huge horde those with nobody in sight walk less often, that much further at a time.
        let halve = zombies.len() > HALVE_FROM;
        // Past twice that, everyone walks half as often again, so a step's cost stops growing so fast.
        let slow = if zombies.len() > 2 * HALVE_FROM { 2 } else { 1 };
        // Speed for those free to walk this step, NaN for the rest.
        let mut walk = vec![f32::NAN; zombies.len()];
        for (z, walk) in zombies.iter_mut().zip(&mut walk) {
            // Their own for life: it decides lane, temper and sway, and deaths shuffle positions in the list.
            let seed = z.roll.to_bits() as u64;
            if std::mem::take(&mut z.moved) {
                continue;
            }
            if z.stun > 0.0 {
                z.stun -= DT;
                continue;
            }
            if (self.tick + seed) % 10 == 0 {
                self.sense(z, seed);
            }
            let c = self.cell(z.pos);
            let ordered = self.horde.as_ref().and_then(|h| h.rallies.get((z.rally as usize).wrapping_sub(1))?.as_ref());
            let field = ordered.map_or(&self.prey, |r| &r.field);
            // A standing wall or gate on the shortest way to the closest person gets chewed.
            if z.lock <= 0.0 {
                if let Some(n) = self.in_the_way(c, field, |b| self.open_terrain(b)) {
                    let count = biters.entry(n).or_insert(0);
                    if *count < 4 {
                        *count += 1;
                        self.wall_hp[n] -= self.wall_bite();
                        if self.wall_hp[n] <= 0.0 {
                            self.breach(n);
                            broke = true;
                        }
                    }
                    // Those who cannot get a bite in wait their turn.
                    continue;
                }
            }
            let every = if !halve || z.lock > 0.0 { slow.min(2) } else if field[c] > steps(FAR_ZOMBIE) { 3 * slow } else { 2 * slow };
            if (self.tick + seed) % every != 0 {
                continue;
            }
            let frenzy = self.horde.as_ref().map_or(1.0, |h| h.frenzy(z.pos));
            let own = if z.kind == Mutant::Runner { 1.6 } else { 1.0 };
            let speed = z.speed * own * frenzy * if self.spikes[c] { 0.4 } else { 1.0 } * every as f32;
            // Nobody to reach: shamble slowly instead of sprinting off.
            *walk = if field[c] != UNREACHED { speed } else { speed * 0.1 };
        }
        self.walk_all(&mut zombies, &walk);
        self.zombies = zombies;
        self.attacked = biters.into_keys().collect();
        if broke {
            self.walls_changed();
        }
    }

    // ---------------------------------------------------------------- mutations

    pub(super) fn open_pit(&mut self) {
        if self.pits.len() >= 4 || self.zombies.is_empty() {
            return;
        }
        let mut best: Option<(usize, P)> = None;
        for _ in 0..30 {
            let q = self.zombies[(self.rng.f() * self.zombies.len() as f32) as usize % self.zombies.len()].pos;
            let clear = self.walkable(self.cell(q))
                && self.pits.iter().all(|o| o.pos.dist(q) > 2.0 * PIT_RADIUS)
                && self.zones.iter().all(|z| Self::edges(&z.poly, z.closed).all(|(a, b)| segment_dist(q, a, b) >= 80.0));
            if clear {
                let mut n = 0;
                self.zombies_near(q, PIT_RADIUS, |_, _| {
                    n += 1;
                    true
                });
                if best.map_or(true, |b| n > b.0) {
                    best = Some((n, q));
                }
            }
        }
        if let Some((_, pos)) = best {
            self.pits.push(Pit { pos, left: PIT_TIME });
        }
    }

    pub(super) fn run_pits(&mut self) {
        if self.tune.mosh_interval > 0.0 && self.stage >= self.tune.mosh_from_stage as usize {
            self.pit_timer += DT;
            if self.pit_timer >= self.tune.mosh_interval {
                self.pit_timer = 0.0;
                self.open_pit();
            }
        }
        let mut pits = std::mem::take(&mut self.pits);
        // Zombies that merged into a giant, removed once every pit is done with the indices.
        let mut merged = Vec::new();
        pits.retain_mut(|pit| {
            let mut caught = Vec::new();
            self.zombies_near(pit.pos, PIT_RADIUS, |i, _| {
                if self.zombies[i].kind == Mutant::Plain {
                    caught.push(i);
                }
                caught.len() < PIT_PULL
            });
            pit.left -= DT;
            let done = pit.left <= DT * 0.5;
            if done {
                // The share of the trapped that goes into giants, ten bodies each.
                let n = caught.len();
                let giants = ((n as f32 * self.tune.giant_share.clamp(0.0, 1.0) / 10.0).round() as usize).min(n / 10);
                for ten in caught.drain(..giants * 10).collect::<Vec<_>>().chunks(10) {
                    self.zombies[ten[0]].kind = Mutant::Giant;
                    merged.extend_from_slice(&ten[1..]);
                }
            }
            for i in caught {
                let z = self.zombies[i];
                if done {
                    self.zombies[i].kind = self.mutation();
                } else if !z.moved && z.stun <= 0.0 && self.walkable(self.cell(z.pos)) {
                    let ring = p(pit.pos.x + z.off.x * 8.0, pit.pos.y + z.off.y * 8.0);
                    self.zombies[i].pos = self.advance(z.pos, ring, 20.0 * DT, |_, b| self.walkable(b));
                    self.zombies[i].moved = true;
                }
            }
            !done
        });
        self.pits = pits;
        if !merged.is_empty() {
            merged.sort_unstable_by(|a, b| b.cmp(a));
            merged.dedup();
            for i in merged {
                self.zombies.swap_remove(i);
            }
            self.index_zombies();
        }
    }

    /// Shares are fractions; whatever is left under 1 stays plain.
    pub(super) fn mutation(&mut self) -> Mutant {
        let t = &self.tune;
        let shares = [(Mutant::Explosive, t.explosive_share), (Mutant::Shielded, t.shielded_share), (Mutant::Swimmer, t.swimmer_share * if self.rules.has(Mutator::Swimmers) { 3.0 } else { 1.0 })];
        let mut roll = self.rng.f() * shares.iter().map(|s| s.1.max(0.0)).sum::<f32>().max(1.0);
        for (kind, share) in shares {
            if roll < share.max(0.0) {
                return kind;
            }
            roll -= share.max(0.0);
        }
        Mutant::Plain
    }

    pub(super) fn swim_pass(&self, c: usize) -> bool {
        self.swim_open(c) && self.wall_hp[c] <= 0.0
    }

    /// Land or water, whether or not a wall stands there.
    pub(super) fn swim_open(&self, c: usize) -> bool {
        self.open_terrain(c) || self.play[c] && self.terrain[c] == Terrain::Water
    }

    /// Swimmers take over from normal movement while in water or when water is the shorter way.
    pub(super) fn run_swimmers(&mut self) {
        let mut broke = false;
        let mut biters = std::collections::BTreeMap::<usize, u8>::new();
        for i in 0..self.zombies.len() {
            let z = self.zombies[i];
            if z.kind != Mutant::Swimmer || z.moved || z.stun > 0.0 {
                continue;
            }
            let c = self.cell(z.pos);
            if self.terrain[c] != Terrain::Water && self.swim[c] >= self.prey[c] {
                continue;
            }
            // Walls in the water, or on the shore, get chewed like any other.
            if let Some(n) = self.in_the_way(c, &self.swim, |b| self.swim_open(b)) {
                self.zombies[i].moved = true;
                let count = biters.entry(n).or_insert(0);
                if *count < 4 {
                    *count += 1;
                    self.wall_hp[n] -= self.wall_bite();
                    if self.wall_hp[n] <= 0.0 {
                        self.breach(n);
                        broke = true;
                    }
                }
                continue;
            }
            if let Some(n) = self.downhill(c, &self.swim, false, |_, b| self.swim_pass(b)) {
                let t = self.center(n);
                self.zombies[i].pos = self.advance(z.pos, p(t.x + z.off.x, t.y + z.off.y), z.speed * DT, |_, b| self.swim_pass(b));
                self.zombies[i].moved = true;
            }
        }
        if broke {
            self.walls_changed();
        }
    }

    /// Explosive mutants go off on touching a wall: 10% of its full HP to every wall cell within 9 m,
    /// and 200 damage to every building with any part that near.
    pub(super) fn run_explosive(&mut self) {
        let mut broke = false;
        let mut i = 0;
        while i < self.zombies.len() {
            let z = self.zombies[i];
            if z.kind != Mutant::Explosive || self.gate_cells(z.pos).is_empty() {
                i += 1;
                continue;
            }
            self.zombies.swap_remove(i);
            self.fx.push(Fx::Boom(z.pos, 9.0));
            let c = self.cell(z.pos);
            let (x, y) = (c % self.gw, c / self.gw);
            let mut houses = std::collections::BTreeSet::new();
            for ny in y.saturating_sub(3)..(y + 4).min(self.gh) {
                for nx in x.saturating_sub(3)..(x + 4).min(self.gw) {
                    let n = ny * self.gw + nx;
                    if self.center(n).dist(z.pos) > 9.0 {
                        continue;
                    }
                    houses.extend(self.building_under(self.center(n)));
                    if self.wall_hp[n] > 0.0 && self.blown.get(&n).map_or(true, |&t| self.time - t >= 10.0) {
                        self.blown.insert(n, self.time);
                        self.wall_hp[n] -= 0.1 * self.full_hp(n);
                        if self.wall_hp[n] <= 0.0 {
                            self.breach(n);
                            broke = true;
                        }
                    }
                }
            }
            let mut down = false;
            for i in houses {
                down |= self.wear(i, 200.0);
            }
            if down {
                self.update_specials();
            }
            self.light_fuel(z.pos, 9.0);
        }
        if broke {
            self.walls_changed();
        }
    }

    pub(super) fn breach(&mut self, c: usize) {
        let at = self.center(c);
        self.breaches.push(at);
        if let Some(z) = self.zones.get(self.wall_zone[c] as usize).filter(|_| self.fell.is_none()) {
            let n = z.poly.len().max(1) as f32;
            let (x, y) = z.poly.iter().fold((0.0, 0.0), |a, q| (a.0 + q.x / n, a.1 + q.y / n));
            let side = match (at.x - x, at.y - y) {
                (dx, dy) if dx.abs() > dy.abs() => if dx > 0.0 { "East" } else { "West" },
                (_, dy) => if dy > 0.0 { "South" } else { "North" },
            };
            self.fell = Some((self.time, side, self.gate[c]));
        }
        self.wall_hp[c] = 0.0;
        self.gate[c] = false;
        for z in [self.wall_zone[c], self.wall_zone2[c]] {
            if let Some(z) = self.zones.get_mut(z as usize) {
                z.breached = true;
            }
        }
    }
}
