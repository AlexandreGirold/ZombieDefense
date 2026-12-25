//! The battle: outbreaks, the fixed step, bites and the end.

use super::*;

impl Game {
    /// New secret outbreak places, each on a street where people are, well apart from each other.
    pub fn randomize_outbreaks(&mut self, seed: u64) {
        if self.civs.is_empty() {
            return;
        }
        let mut rng = Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        // Well inside the city: never near the edge of the stage.
        let square = [p(0.0, 0.0), p(self.map.w, 0.0), p(self.map.w, self.map.h), p(0.0, self.map.h)];
        let outline: Vec<P> = self.stage_poly().map_or(square.to_vec(), <[P]>::to_vec);
        let span = |v: fn(&P) -> f32| outline.iter().map(v).fold(f32::MIN, f32::max) - outline.iter().map(v).fold(f32::MAX, f32::min);
        let margin = self.tune.outbreak_edge_margin * span(|q| q.x).min(span(|q| q.y));
        let inland = |q: P| Self::edges(&outline, true).all(|(a, b)| segment_dist(q, a, b) >= margin);
        let mut spots: Vec<P> = if self.rules.has(Mutator::FromEdges) { self.edge_spots() } else { self.civs.iter().map(|c| c.pos).filter(|&q| inland(q)).collect() };
        if spots.is_empty() {
            spots = self.civs.iter().map(|c| c.pos).collect();
        }
        // A packed little stage is lost in seconds: one horde only, starting where few people are.
        let small = self.walkable_land < SMALL_STAGE;
        if small {
            let at: Vec<P> = self.civs.iter().map(|c| c.pos).collect();
            let mut quiet: Vec<(usize, P)> = (0..200)
                .map(|_| spots[(rng.f() * spots.len() as f32) as usize % spots.len()])
                .map(|q| (at.iter().filter(|c| c.dist(q) < 80.0).count(), q))
                .collect();
            quiet.sort_by_key(|s| s.0);
            spots = quiet.into_iter().take(40).map(|s| s.1).collect();
        }
        // More ground, more hordes, spread over it (all of Paris would take over 300).
        const MOST_HORDES: usize = 150;
        let km2 = area(&outline) / 1e6;
        let count = ((km2 * self.tune.outbreaks_per_km2).round() as usize).clamp((self.tune.outbreaks_min as usize).max(1), MOST_HORDES);
        let count = if small { 1 } else { count };
        let spacing = (area(&outline) / count as f32).sqrt();
        let mut picks: Vec<P> = Vec::new();
        for i in 0..1000 {
            let q = spots[(rng.f() * spots.len() as f32) as usize % spots.len()];
            // The wanted spacing shrinks if the area is too small for it.
            if picks.iter().all(|o| o.dist(q) > spacing * (1.0 - i as f32 / 1000.0)) {
                picks.push(q);
                if picks.len() == count {
                    break;
                }
            }
        }
        self.outbreaks = picks;
    }

    /// Hordes never rise inside a safe zone or against its walls: move those somewhere else.
    pub(super) fn clear_outbreaks(&mut self) {
        let clear = |g: &Game, q: P, gap: f32| {
            g.inside[g.cell(q)] == 0 && g.zones.iter().filter(|z| z.closed).all(|z| Self::edges(&z.poly, true).all(|(a, b)| segment_dist(q, a, b) >= gap))
        };
        let mut from: Vec<P> = if self.rules.has(Mutator::FromEdges) { self.edge_spots() } else { Vec::new() };
        if from.is_empty() {
            from = self.civs.iter().map(|c| c.pos).collect();
        }
        for i in 0..self.outbreaks.len() {
            if clear(self, self.outbreaks[i], OUTBREAK_GAP) {
                continue;
            }
            // Relax the distance only when the stage has no room for it.
            for gap in [OUTBREAK_GAP, OUTBREAK_GAP / 3.0, 0.0] {
                let spots: Vec<P> = from.iter().copied().filter(|&q| clear(self, q, gap)).collect();
                if spots.is_empty() {
                    continue;
                }
                // Of a few random spots, the one furthest from the other hordes.
                let apart = |q: P| self.outbreaks.iter().enumerate().filter(|o| o.0 != i).map(|o| o.1.dist(q)).fold(f32::MAX, f32::min);
                let picks: Vec<P> = (0..20).map(|_| spots[(self.rng.f() * spots.len() as f32) as usize % spots.len()]).collect();
                if let Some(best) = picks.into_iter().max_by(|&a, &b| apart(a).total_cmp(&apart(b))) {
                    self.outbreaks[i] = best;
                }
                break;
            }
        }
    }

    pub fn start(&mut self) {
        if self.phase != Phase::Planning || self.cash < 0 || self.rule_block().is_some() {
            return;
        }
        if self.has(Perk::WeakBridges) {
            self.bridges.iter_mut().for_each(|b| b.hp = b.hp.min(b.max_hp * 0.28));
        }
        self.phase = Phase::Battle;
        self.update_zones();
        let mut units = std::mem::take(&mut self.units);
        for u in &mut units {
            // Again, in case the control panel changed the table since placing.
            (u.ammo, u.reloads) = (magazine(&self.tune, u.kind, u.level), self.tune.weapons[u.kind as usize].outside);
            u.cooldown = if u.kind.on_roof() && !self.supplied(u.pos) { self.tune.outside_delay } else { 0.0 };
            // Lobbing guns start out of step, and stay so: they fire at a steady rate from there.
            if matches!(u.kind, Kind::Mortar | Kind::FireMortar | Kind::GasMortar | Kind::Howitzer | Kind::Mlrs) {
                u.cooldown += self.rng.range(0.0, 1.5);
            }
        }
        self.units = units;
        self.delay_ships();
        if let Some(h) = &self.horde {
            for (o, &spot) in self.outbreaks.iter_mut().zip(&h.spots) {
                *o = spot;
            }
        }
        self.clear_outbreaks();
        // A city's people in place order: neighbours in the list then share memory, as the zombies do.
        if self.civs.len() > 10_000 {
            let mut civs = std::mem::take(&mut self.civs);
            civs.sort_by_cached_key(|c| self.bucket(c.pos));
            self.civs = civs;
        }
        let each = self.tune.outbreak_size + tuning::HORDE_PER_STAGE * (self.stage as u32 - 1);
        let size = (each as f32 * self.rules.horde()).round() as u32;
        // Against a player a handful is shot before it can be steered: a small stage's one horde is bigger.
        let floor = if self.horde.is_some() { horde::FEWEST_STARTING / self.outbreaks.len().max(1) as u32 } else { 0 };
        let size = size.max(floor);
        for o in self.outbreaks.clone() {
            let mut made = 0;
            // Only where one can walk to from there: a zombie in a closed yard next door never gets out.
            let street = self.walk_area(self.cell(o), 3000);
            // The search widens, so walling in a ring only pushes the outbreak outwards.
            for i in 0..20_000 {
                let big = self.horde.as_ref().is_some_and(|h| h.has(horde::ZPerk::BigStart));
                if made == size * if big { 3 } else { 2 } / 2 {
                    break;
                }
                let r = 25.0 + i as f32 / 20.0;
                let q = p(o.x + self.rng.range(-r, r), o.y + self.rng.range(-r, r));
                let c = self.cell(q);
                if self.walkable(c) && self.inside[c] == 0 && (street.len() < 100 || street.contains(&c)) {
                    self.spawn_zombie(q);
                    made += 1;
                }
            }
        }
    }

    /// About `most` cells one can walk to from `c`, the nearest ones.
    fn walk_area(&self, c: usize, most: usize) -> std::collections::HashSet<usize> {
        let mut seen = std::collections::HashSet::from([c]);
        let mut todo = std::collections::VecDeque::from([c]);
        while let Some(c) = todo.pop_front().filter(|_| seen.len() < most) {
            self.neighbors(c, |_, b| self.walkable(b), |n| if seen.insert(n) { todo.push_back(n) });
        }
        seen
    }

    pub(super) fn rise(&mut self) {
        let mut up = Vec::new();
        let now = self.time + 1e-3;
        self.rising.retain(|&(due, q)| due > now || {
            up.push(q);
            false
        });
        up.into_iter().for_each(|q| self.spawn_zombie(q));
    }

    pub fn spawn_zombie(&mut self, pos: P) {
        let mut pos = self.clamp(pos);
        let c = self.cell(pos);
        if self.wall_hp[c] > 0.0 {
            // Bitten in a gateway: rise beside the wall, outside first, never inside it.
            let (x, y, w) = (c % self.gw, c / self.gw, self.gw);
            let near = (y.saturating_sub(4)..(y + 5).min(self.gh))
                .flat_map(|ny| (x.saturating_sub(4)..(x + 5).min(w)).map(move |nx| ny * w + nx))
                .filter(|&n| self.walkable(n))
                .min_by(|&a, &b| (self.inside[a] > 0).cmp(&(self.inside[b] > 0)).then(self.center(a).dist(pos).total_cmp(&self.center(b).dist(pos))));
            pos = near.map_or(pos, |n| self.center(n));
        }
        let roll = self.rng.f();
        let speed = self.speed_for(roll);
        let off = p(self.rng.range(-1.0, 1.0), self.rng.range(-1.0, 1.0));
        self.zombies.push(Zombie { kind: Mutant::Plain, roll, pos, speed, off, dir: p(0.0, 0.0), prey: pos, lock: 0.0, damage: 0.0, stun: 0.0, moved: false, rally: 0 });
    }

    pub(super) fn speed_for(&self, roll: f32) -> f32 {
        self.tune.zombie_speed_min + (self.tune.zombie_speed_max - self.tune.zombie_speed_min) * roll
    }

    /// HP of a plain zombie right now; see `max_hp` for mutants.
    pub fn zombie_hp(&self) -> f32 {
        let t = &self.tune;
        let hp = (1.0 + ((self.time - t.zombie_hp_delay).max(0.0) / 60.0) * t.zombie_hp_per_minute).min(t.zombie_hp_max).max(1.0);
        if self.rules.has(Mutator::Tough) { (hp * 5.0).min(40.0) } else { hp }
    }

    pub fn max_hp(&self, z: &Zombie) -> f32 {
        self.zombie_hp() * self.thick() * self.hp_factor(z.kind)
    }

    /// What the zombie player's Thick Hide adds.
    pub(super) fn thick(&self) -> f32 {
        if self.horde.as_ref().is_some_and(|h| h.has(horde::ZPerk::ThickHide)) { 1.3 } else { 1.0 }
    }

    pub(super) fn hp_factor(&self, kind: Mutant) -> f32 {
        match kind {
            Mutant::Plain | Mutant::Runner => 1.0,
            // 9x with the default multiplier of 3.
            Mutant::Giant => 3.0 * self.tune.mutant_hp_multiplier,
            _ => self.tune.mutant_hp_multiplier,
        }
    }

    /// Small-arms damage after a shield; snipers and blasts pierce it.
    pub(super) fn vs_shield(&self, z: &Zombie, damage: f32) -> f32 {
        if z.kind == Mutant::Shielded {
            (damage - self.tune.shield_block).max(0.0)
        } else {
            damage
        }
    }

    /// Cut to one decimal, so a lost 3.95% never reads "4.0%".
    pub fn saved_percent(&self) -> f32 {
        let saved = self.civs.len() + (self.airlifted + self.riding()) as usize;
        (1000 * saved / self.initial_civs.max(1)) as f32 / 10.0
    }

    /// Sets off napalm drums at once and C4 once armed.
    pub fn detonate_c4(&mut self) -> Result<(), &'static str> {
        let armed = self.time >= self.tune.weapons[Kind::C4 as usize].reload;
        let mut any = false;
        for (i, u) in self.units.iter_mut().enumerate().filter(|(_, u)| !u.dead && (u.kind == Kind::Napalm || u.kind == Kind::C4 && armed)) {
            if self.phase != Phase::Battle {
                break;
            }
            u.dead = true;
            any = true;
            let w = self.tune.weapons[u.kind as usize];
            let (effect, structure) = if u.kind == Kind::C4 { (Effect::Damage, 800.0) } else { (Effect::Fire(w.damage, w.lasts), 0.0) };
            self.blasts.push(Blast { at: u.pos, radius: w.radius, damage: w.damage, delay: 0.0, hits_safe_zones: false, heavy: structure > 0.0, structure, effect, by: By::Unit(i), unit: None, from: None });
        }
        let waiting = !armed && self.units.iter().any(|u| !u.dead && u.kind == Kind::C4);
        match any {
            true => Ok(()),
            false if waiting => Err("C4 arms 15 s after READY"),
            false => Err("No C4 or napalm placed"),
        }
    }

    /// Advance the battle by one fixed step of `DT` seconds.
    /// One whole step, or the rest of one that `step_part` began.
    pub fn step(&mut self) {
        while !self.step_part() {}
    }

    /// A quarter of a step, so that a big battle can spread one over several frames of the screen. True
    /// when the step is over. Nothing else should change the game while `mid_step`.
    pub fn step_part(&mut self) -> bool {
        if self.phase != Phase::Battle {
            self.part = 0;
            return true;
        }
        match self.part {
            0 => self.begin_step(),
            1 => {
                self.index_zombies();
                self.move_civs();
            }
            2 => {
                // Both mark whoever they move as stunned for this step, so `move_zombies` leaves them alone.
                self.run_swimmers();
                self.run_pits();
                self.move_zombies();
                self.run_explosive();
            }
            _ => self.end_step(),
        }
        self.part = (self.part + 1) % 4;
        self.part == 0
    }

    pub fn mid_step(&self) -> bool {
        self.part > 0
    }

    fn begin_step(&mut self) {
        self.time += DT;
        self.tick += 1;
        self.sweep_fields();
        self.recharge_step();
        if self.tick % 10 == 6 {
            self.update_zones();
        }
        if self.tick % 5 == 1 {
            self.index_people();
        }
        let speeds = (self.tune.zombie_speed_min, self.tune.zombie_speed_max);
        if speeds != self.speeds {
            self.speeds = speeds;
            for i in 0..self.zombies.len() {
                self.zombies[i].speed = self.speed_for(self.zombies[i].roll);
            }
        }
        self.update_swim();
        // Neighbours in the list share memory; without this a big horde spends its time on cache misses.
        if self.tick % 20 == 3 {
            let (w, gh) = (self.gw, self.gh);
            self.zombies.sort_by_cached_key(|z| (z.pos.y / CELL) as usize % gh * w + (z.pos.x / CELL) as usize);
        }
    }

    fn end_step(&mut self) {
        self.index_zombies();
        self.run_specials();
        self.run_horde();
        self.run_cards();
        self.run_vehicles();
        self.fire_units();
        self.fire_officers();
        self.explode();
        self.run_hazards();
        self.bite();
        self.die_out();
        let before = self.zombies.len();
        let mut zombies = std::mem::take(&mut self.zombies);
        zombies.retain(|z| z.damage < self.max_hp(z));
        self.zombies = zombies;
        self.kills += (before - self.zombies.len()) as u32;
        self.officers.retain(|o| !o.dead);
        self.check_end();
    }

    pub(super) fn update_zones(&mut self) {
        self.zones.iter_mut().for_each(|z| z.people = 0);
        for i in 0..self.civs.len() {
            let z = self.inside[self.cell(self.civs[i].pos)];
            if z > 0 {
                self.zones[z as usize - 1].people += 1;
            }
        }
    }

    pub(super) fn index_zombies(&mut self) {
        self.zombie_cells.drain(..).for_each(|c| self.zombies_at[c] = 0);
        let bw = (self.map.w / BUCKET) as usize + 1;
        let bh = (self.map.h / BUCKET) as usize + 1;
        let bucket = |q: P| ((q.y / BUCKET) as usize).min(bh - 1) * bw + ((q.x / BUCKET) as usize).min(bw - 1);
        self.bucket_start.clear();
        self.bucket_start.resize(bw * bh + 1, 0);
        self.boomers.clear();
        self.boomers.extend((0..self.zombies.len()).filter(|&i| self.zombies[i].kind == Mutant::Explosive));
        for i in 0..self.zombies.len() {
            let q = self.zombies[i].pos;
            self.bucket_start[bucket(q)] += 1;
            let c = self.cell(q);
            if self.zombies_at[c] == 0 {
                self.zombie_cells.push(c);
            }
            self.zombies_at[c] = self.zombies_at[c].saturating_add(1);
        }
        let mut sum = 0;
        for s in &mut self.bucket_start {
            sum += *s;
            *s = sum;
        }
        self.bucket_items.resize(self.zombies.len(), 0);
        for (i, z) in self.zombies.iter().enumerate() {
            let b = bucket(z.pos);
            self.bucket_start[b] -= 1;
            self.bucket_items[self.bucket_start[b] as usize] = i as u32;
        }
    }

    /// A fallen bridge turns into water and drowns whoever stood on it.
    pub fn collapse(&mut self, i: usize) {
        self.bridges[i].down = true;
        self.bridges[i].hp = 0.0;
        let cells = &self.bridges[i].cells;
        if self.has(Perk::CollapseGas) && !cells.is_empty() {
            self.hazards.push(Hazard { by: By::Nobody, wild: false, at: self.center(cells[cells.len() / 2]), radius: 60.0, left: 8.0, effect: Effect::Gas(8.0) });
        }
        for c in self.bridges[i].cells.clone() {
            // Cells shared with a standing bridge stay up.
            if !self.bridges.iter().any(|o| !o.down && o.cells.binary_search(&c).is_ok()) {
                self.terrain[c] = Terrain::Water;
                if self.wall_hp[c] > 0.0 {
                    self.breach(c);
                }
                self.spikes[c] = false;
            }
        }
        let mut zombies = std::mem::take(&mut self.zombies);
        let before = zombies.len();
        zombies.retain(|z| z.kind == Mutant::Swimmer || self.terrain[self.cell(z.pos)] != Terrain::Water);
        self.kills += (before - zombies.len()) as u32;
        self.zombies = zombies;
        let mut civs = std::mem::take(&mut self.civs);
        civs.retain(|c| self.terrain[self.cell(c.pos)] != Terrain::Water);
        self.civs = civs;
        let mut rising = std::mem::take(&mut self.rising);
        rising.retain(|r| self.terrain[self.cell(r.1)] != Terrain::Water);
        self.rising = rising;
        let mut officers = std::mem::take(&mut self.officers);
        officers.retain(|o| self.terrain[self.cell(o.pos)] != Terrain::Water);
        self.officers = officers;
        self.rescue_drivers();
        self.dirty = true;
        self.index_zombies();
    }

    pub(super) fn bitten(&self, q: P) -> bool {
        let c = self.cell(q);
        let w = self.gw;
        self.zombies_at[c] > 0
            || [c.wrapping_sub(1), c + 1, c.wrapping_sub(w), c + w].iter().any(|&n| n < self.zombies_at.len() && self.zombies_at[n] > 0 && self.walkable(n))
    }

    pub(super) fn bite(&mut self) {
        let mut turned = Vec::new();
        let mut civs = std::mem::take(&mut self.civs);
        let near = self.near_zombies();
        civs.retain(|c| {
            let b = near.at(c.pos) && self.bitten(c.pos);
            if b {
                turned.push(c.pos);
            }
            !b
        });
        self.civs = civs;
        let mut officers = std::mem::take(&mut self.officers);
        let mut blown = Vec::new();
        for o in &mut officers {
            if !o.dead && self.bitten(o.pos) {
                if !o.medic_used && self.coverage_by(Ability::Medic, o.pos) > 0 {
                    o.medic_used = true;
                    let mut biter: Option<(usize, f32)> = None;
                    self.zombies_near(o.pos, 2.0 * CELL, |i, d| {
                        if biter.map_or(true, |(_, best)| d < best) {
                            biter = Some((i, d));
                        }
                        true
                    });
                    if let Some((i, _)) = biter {
                        self.zombies[i].damage = f32::MAX;
                    }
                    continue;
                }
                o.dead = true;
                if self.has(Perk::ExplodingOfficers) {
                    if self.ultra() {
                        blown.push(o.pos);
                    }
                    let mut hit = Vec::new();
                    self.zombies_near(o.pos, 10.0, |i, _| {
                        hit.push(i);
                        true
                    });
                    hit.into_iter().for_each(|i| self.zombies[i].damage += 30.0);
                    self.fx.push(Fx::Boom(o.pos, 10.0));
                } else {
                    turned.push(o.pos);
                }
            }
        }
        self.officers = officers;
        blown.into_iter().for_each(|at| self.kill_friends(at, 10.0));
        if !turned.is_empty() {
            self.last_infection = self.time;
        }
        for i in 0..self.horde_bites(turned.len()) {
            turned.push(turned[i % turned.len()]);
        }
        let due = self.time + self.tune.turn_delay;
        self.rising.extend(turned.into_iter().map(|q| (due, q)));
        self.rise();
    }

    /// Seconds until the last stragglers drop, once that is worth showing: not during the opening.
    pub fn dying_in(&self) -> Option<u32> {
        let quiet = self.time - self.last_infection;
        let few = !self.zombies.is_empty() && self.zombies.len() <= self.tune.die_out_count as usize;
        (self.phase == Phase::Battle && few && self.rising.is_empty() && self.time >= 30.0 && quiet >= 5.0).then(|| (self.tune.die_out_wait - quiet).max(0.0).ceil() as u32)
    }

    pub(super) fn die_out(&mut self) {
        let quiet = self.time - self.last_infection >= self.tune.die_out_wait;
        self.dying_out = quiet && !self.zombies.is_empty() && self.zombies.len() <= self.tune.die_out_count as usize;
        if self.dying_out {
            // A few per step, so the last of them fall over about three seconds.
            let dying = (self.tune.die_out_count as usize).div_ceil((3.0 / DT) as usize);
            let left = self.zombies.len().saturating_sub(dying);
            self.kills += (self.zombies.len() - left) as u32;
            self.zombies.truncate(left);
        }
    }

    pub(super) fn check_end(&mut self) {
        self.horde_verdict();
        if self.phase != Phase::Battle {
            return;
        }
        if self.saved_percent() < 4.0 {
            self.phase = Phase::Lost;
        } else if self.zombies.is_empty() && self.rising.is_empty() || self.civs.is_empty() {
            // No civilians left in the city but enough flown out: the score is final.
            self.phase = Phase::Won;
        } else {
            // Horde cut off from everyone (blown bridges): count down and call it.
            let stuck = self.tick > 20 && self.rising.is_empty() && self.zombies.iter().all(|z| {
                let c = self.cell(z.pos);
                self.prey[c] == UNREACHED && (z.kind != Mutant::Swimmer || self.swim[c] == UNREACHED)
            });
            self.stalled = if stuck { self.stalled + DT } else { 0.0 };
            if self.stalled >= 15.0 {
                self.phase = Phase::Won;
            }
        }
    }
}
