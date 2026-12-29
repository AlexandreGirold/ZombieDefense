//! Guns, area weapons, hazards, blasts and what they break.

use super::*;

impl Game {
    /// The gun a shell in flight came from. Its flight lasts distance / shell speed.
    pub fn shell_origin(&self, b: &Blast) -> Option<P> {
        b.unit.and_then(|u| self.units.get(u)).map(|u| u.pos)
    }

    /// Behind the walls of a safe zone nobody has broken into.
    pub fn sheltered(&self, q: P) -> bool {
        let z = self.inside[self.cell(q)];
        z > 0 && !self.zones[z as usize - 1].breached
    }

    /// Whether a heavy strike here would hit (our walls, a roof with one of our guns).
    pub fn strike_risk(&self, at: P, radius: f32) -> (bool, bool) {
        let cell = |v: f32, n: usize| ((v / CELL).max(0.0) as usize).min(n - 1);
        let walls = (cell(at.y - radius, self.gh)..=cell(at.y + radius, self.gh))
            .flat_map(|y| (cell(at.x - radius, self.gw)..=cell(at.x + radius, self.gw)).map(move |x| y * self.gw + x))
            .any(|c| self.wall_hp[c] > 0.0 && self.center(c).dist(at) <= radius);
        let guns = self.units.iter().filter(|u| !u.dead).filter_map(|u| u.building).any(|i| {
            let house = &self.map.buildings[i];
            !self.fallen(i) && (house.center.dist(at) <= radius || point_in(&house.poly, at))
        });
        (walls, guns)
    }

    /// The one friendly-fire rule, for every area weapon: it kills people outside intact safe zones.
    pub fn blast_kills(&self, b: &Blast, q: P) -> bool {
        q.dist(b.at) <= b.radius && (b.hits_safe_zones || !self.sheltered(q) || self.ultra() && b.automatic())
    }

    /// Where an area weapon should fire: a thick crowd, preferably near a safe zone, with some luck
    /// so that guns do not all pick the same spot. Scored on the coarse zombie grid.
    pub(super) fn area_target(&mut self, from: P, min: f32, max: f32, sight: bool) -> Option<P> {
        let bw = (self.map.w / BUCKET) as usize + 1;
        let mut best: Option<(f32, P)> = None;
        for b in 0..self.bucket_start.len().saturating_sub(1) {
            let (start, end) = (self.bucket_start[b] as usize, self.bucket_start[b + 1] as usize);
            if start == end {
                continue;
            }
            let at = p(((b % bw) as f32 + 0.5) * BUCKET, ((b / bw) as f32 + 0.5) * BUCKET);
            let d = at.dist(from);
            if d < min || d > max {
                continue;
            }
            let to_zone = self
                .zones
                .iter()
                .filter(|z| z.closed && !z.breached)
                .flat_map(|z| Self::edges(&z.poly, true))
                .map(|(a, c)| segment_dist(at, a, c))
                .fold(f32::MAX, f32::min);
            let near = (1.0 - to_zone / 100.0).max(0.0);
            let luck = self.rng.f() * self.tune.target_randomness;
            let score = (end - start) as f32 * (1.0 + self.tune.target_zone_weight * near) * (1.0 + luck);
            if best.map_or(true, |(s, _)| score > s) {
                // One of the bucket's zombies, from a random start; a tank needs to see it.
                let first = (self.rng.f() * (end - start) as f32) as usize;
                let seen = (0..end - start).map(|i| self.zombies[self.bucket_items[start + (first + i) % (end - start)] as usize].pos).find(|&z| (min..=max).contains(&z.dist(from)) && (!sight || self.line_of_sight(from, z, None)));
                if let Some(z) = seen {
                    best = Some((score, z));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Live zombies within `radius` of `at`.
    pub(super) fn zombies_near(&self, at: P, radius: f32, mut f: impl FnMut(usize, f32) -> bool) {
        let bw = (self.map.w / BUCKET) as usize + 1;
        let bh = (self.map.h / BUCKET) as usize + 1;
        let (x0, x1) = (((at.x - radius).max(0.0) / BUCKET) as usize, (((at.x + radius) / BUCKET) as usize).min(bw - 1));
        let (y0, y1) = (((at.y - radius).max(0.0) / BUCKET) as usize, (((at.y + radius) / BUCKET) as usize).min(bh - 1));
        let hp = self.zombie_hp() * self.thick();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let b = y * bw + x;
                for &i in &self.bucket_items[self.bucket_start[b] as usize..self.bucket_start[b + 1] as usize] {
                    let z = &self.zombies[i as usize];
                    let d = z.pos.dist(at);
                    let hp = hp * self.hp_factor(z.kind);
                    if d <= radius && z.damage < hp && !f(i as usize, d) {
                        return;
                    }
                }
            }
        }
    }

    /// Does the ground leave `b` visible from `a`, `own` being the roof the gun stands on? Buildings never block.
    pub fn line_of_sight(&self, a: P, b: P, own: Option<usize>) -> bool {
        if self.map.elev.h.is_empty() {
            return true;
        }
        let eye = self.map.ground(a) + own.map_or(0.0, |o| self.map.buildings[o].height) + 1.5;
        let target = self.map.ground(b) + 1.5;
        // The elevation grid is about 10 m, so sampling twice that far apart is enough for moving guns.
        let steps = (a.dist(b) / 20.0).ceil() as usize;
        (1..steps).all(|i| {
            let t = i as f32 / steps as f32;
            self.map.ground(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)) < eye + (target - eye) * t
        })
    }

    /// What a fixed gun sees out to `reach`, worked out once per place. Over the whole of a big city it
    /// would cost 2 ms and half a megabyte a gun.
    pub fn sight(&self, at: P, own: Option<usize>, reach: f32) -> Arc<Sight> {
        let len = Sight::steps(&self.map, reach);
        let key = [at.x.to_bits(), at.y.to_bits(), own.map_or(0, |o| o as u32 + 1), len as u32];
        self.sights.0.lock().unwrap().entry(key).or_insert_with(|| Arc::new(Sight::new(&self.map, at, own, len))).clone()
    }

    /// Is the flat line from a roof gun to `b` free of buildings? Only the rail bolt cares.
    pub fn bolt_clear(&self, a: P, b: P, own: Option<usize>) -> bool {
        const STEP: f32 = CELL * 0.5;
        let own = own.map_or(0, |b| b as u32 + 1);
        let n = (a.dist(b) / STEP) as usize;
        (1..=n).all(|i| {
            let t = i as f32 * STEP / a.dist(b);
            let c = self.cell(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
            self.terrain[c] != Terrain::Building || self.building_at[c] == own
        })
    }

    /// Turn a cone weapon. A sniper turned in battle holds fire while its cone swings round.
    pub fn aim(&mut self, i: usize, angle: f32) {
        let battle = self.phase == Phase::Battle;
        if let Some(u) = self.units.get_mut(i).filter(|u| u.aim != angle) {
            u.aim = angle;
            if battle && u.kind == Kind::Sniper {
                u.cooldown = u.cooldown.max(REAIM_BLACKOUT);
            }
        }
    }

    /// Nearest zombie in the ring [min, max] (and cone) that can be seen.
    pub(super) fn find_target(&self, u: &Unit, min: f32, max: f32, cone: Option<f32>, need_sight: bool) -> Option<usize> {
        // Guns on roofs never move, so their view is kept; vehicles look as they go.
        let sight = (need_sight && u.building.is_some()).then(|| self.sight(u.pos, u.building, max));
        // An exploding zombie opens a wall of any level, so direct-fire guns take those first.
        if need_sight && !matches!(u.kind, Kind::Sniper | Kind::Mortar) {
            let first = self.boomers.iter().filter_map(|&i| {
                let z = self.zombies.get(i).filter(|z| z.kind == Mutant::Explosive && z.damage < self.max_hp(z))?;
                let d = z.pos.dist(u.pos);
                let seen = d >= min && d <= max
                    && cone.map_or(true, |half| angle_between((z.pos.y - u.pos.y).atan2(z.pos.x - u.pos.x), u.aim) <= half)
                    && (u.kind != Kind::Railgun || self.bolt_clear(u.pos, z.pos, u.building))
                    && sight.as_ref().map_or_else(|| self.line_of_sight(u.pos, z.pos, None), |s| s.sees(z.pos));
                seen.then_some((d, i))
            });
            if let Some((_, i)) = first.min_by(|a, b| a.0.total_cmp(&b.0)) {
                return Some(i);
            }
        }
        // Search close first so dense hordes do not cost a full-range scan.
        // Snipers look over their whole cone at once: any mutant beats a nearer plain zombie.
        let sniper = u.kind == Kind::Sniper;
        let mut r = if sniper { max } else { (min + 40.0).min(max) };
        loop {
            let mut found: [(f32, usize); 8] = [(f32::MAX, usize::MAX); 8];
            self.zombies_near(u.pos, r, |i, d| {
                let z = self.zombies[i].pos;
                let key = if sniper && self.zombies[i].kind == Mutant::Plain { d + 1e7 } else { d };
                if d >= min && key < found[7].0 && cone.map_or(true, |half| angle_between((z.y - u.pos.y).atan2(z.x - u.pos.x), u.aim) <= half)
                    // Checked here, or eight zombies behind a house or a hill would hide the one in the street.
                    && (u.kind != Kind::Railgun || self.bolt_clear(u.pos, z, u.building))
                    && sight.as_ref().map_or(true, |s| s.sees(z))
                {
                    found[7] = (key, i);
                    found.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                }
                true
            });
            for &(_, i) in found.iter().filter(|f| f.1 != usize::MAX) {
                let z = self.zombies[i].pos;
                if !need_sight || sight.is_some() || self.line_of_sight(u.pos, z, None) {
                    return Some(i);
                }
            }
            if r >= max {
                return None;
            }
            r = (r * 2.0).min(max);
        }
    }

    pub(super) fn fire_units(&mut self) {
        let mut units = std::mem::take(&mut self.units);
        for (ui, u) in units.iter_mut().enumerate() {
            if u.dead {
                continue;
            }
            let w = self.tune.weapons[u.kind as usize];
            if let Some(f) = u.fuse.as_mut() {
                *f -= DT;
                if *f <= 0.0 {
                    u.dead = true;
                    let effect = match u.kind {
                        Kind::ChemMine => Effect::Gas(w.lasts),
                        Kind::Oil => Effect::Fire(w.damage, w.lasts),
                        _ => Effect::Damage,
                    };
                    self.blasts.push(Blast { at: u.pos, radius: w.radius, damage: w.damage, delay: 0.0, hits_safe_zones: false, heavy: false, structure: 0.0, effect, by: By::Unit(ui), unit: Some(ui), from: None });
                }
                continue;
            }
            u.cooldown -= DT;
            if self.horde.as_ref().is_some_and(|h| h.jammed(u.pos)) {
                // Shots do not pile up while it is jammed.
                u.cooldown = u.cooldown.max(DT);
            }
            if u.cooldown > 0.0 {
                continue;
            }
            if u.ammo == 0 {
                let supplied = self.supplied(u.pos);
                if u.kind == Kind::Turret || !supplied && u.reloads == 0 {
                    continue;
                }
                if !supplied {
                    u.reloads -= 1;
                }
                u.ammo = magazine(&self.tune, u.kind, u.level);
                u.cooldown = w.reload / self.bonus(Ability::Supply, u.pos, 0.3, 0.15);
                continue;
            }
            let speed = if self.roof_has(u.building, Ability::Speed) { 1.6 } else { 1.0 };
            let haste = speed * self.bonus(Ability::CommandPost, u.pos, 0.25, 0.125) * self.rallied(u.pos);
            let (min, max) = self.reach(u).unwrap_or((0.0, 0.0));
            let max = max * self.bonus(Ability::RadioTower, u.pos, 0.5, 0.25);
            let rate = (w.rate * haste).max(1e-3);
            match u.kind {
                Kind::Garrison | Kind::Turret | Kind::Sniper => {
                    // Fire rates above the tick rate shoot several times per step; the remainder carries over.
                    let shots = (((DT - u.cooldown) * rate) as u32).max(1).min(u.ammo);
                    u.cooldown += shots as f32 / rate;
                    for _ in 0..shots {
                        let Some(t) = self.find_target(u, min, max, u.kind.cone(), true) else {
                            u.cooldown = 0.25;
                            break;
                        };
                        let z = self.zombies[t];
                        let hp = self.max_hp(&z);
                        let damage = if u.kind == Kind::Sniper { w.damage } else { self.vs_shield(&z, w.damage) };
                        let z = &mut self.zombies[t];
                        z.damage += damage;
                        u.ammo -= 1;
                        if z.damage >= hp {
                            u.kills += 1;
                        }
                        let to = z.pos;
                        if u.kind.cone().is_none() {
                            u.aim = (to.y - u.pos.y).atan2(to.x - u.pos.x);
                        }
                        self.fx.push(Fx::Shot(u.pos, to));
                    }
                }
                Kind::Railgun => match self.find_target(u, min, max, u.kind.cone(), true) {
                    Some(t) => {
                        u.kills += self.pierce(u, self.zombies[t].pos, max, w.damage);
                        u.cooldown = 1.0 / rate;
                        u.ammo -= 1;
                    }
                    None => u.cooldown = 0.25,
                },
                Kind::Mortar | Kind::FireMortar | Kind::GasMortar | Kind::Howitzer | Kind::Mlrs => match self.area_target(u.pos, min, max, false) {
                    Some(target) => {
                        u.aim = (target.y - u.pos.y).atan2(target.x - u.pos.x);
                        let damage = hit_damage(&self.tune, u.kind, u.level);
                        let effect = match u.kind {
                            Kind::FireMortar => Effect::Fire(damage, w.lasts),
                            Kind::GasMortar => Effect::Gas(w.lasts),
                            _ => Effect::Damage,
                        };
                        self.fx.push(Fx::Launch(u.pos));
                        // The rocket launcher empties itself in one salvo.
                        let salvo = if u.kind == Kind::Mlrs { u.ammo } else { 1 };
                        let structure = if u.kind == Kind::Howitzer { damage } else { 0.0 };
                        for i in 0..salvo {
                            let mut at = target;
                            if u.kind == Kind::Mlrs {
                                let (a, r) = (self.rng.range(0.0, std::f32::consts::TAU), 18.0 * self.rng.f().sqrt());
                                at = p(at.x + a.cos() * r, at.y + a.sin() * r);
                            }
                            let flight = if u.kind == Kind::Howitzer { 4.0 } else { at.dist(u.pos) / self.tune.mortar_shell_speed.max(1.0) };
                            let delay = flight + i as f32 / rate;
                            self.blasts.push(Blast { at, radius: w.radius, damage, delay, hits_safe_zones: false, heavy: structure > 0.0, structure, effect, by: By::Unit(ui), unit: Some(ui), from: None });
                        }
                        u.cooldown = if u.kind == Kind::Mlrs { salvo as f32 / rate } else { 1.0 / rate };
                        u.ammo -= salvo;
                    }
                    None => u.cooldown = self.rng.range(0.2, 1.0),
                },
                Kind::Mine | Kind::ChemMine => {
                    let mut near = false;
                    self.zombies_near(u.pos, w.range, |_, _| {
                        near = true;
                        false
                    });
                    if near {
                        u.fuse = Some(w.reload);
                    }
                }
                Kind::Spikes | Kind::C4 | Kind::Napalm | Kind::Oil => u.cooldown = 1e9,
            }
        }
        self.units = units;
    }

    /// The rail bolt: hurts every zombie on the line through `target` until a safe zone wall (not the
    /// one of the zone the gun stands in), rising ground, the map edge or `range`.
    pub(super) fn pierce(&mut self, u: &Unit, target: P, range: f32, damage: f32) -> u32 {
        const STEP: f32 = CELL * 0.5;
        let d = u.pos.dist(target).max(0.1);
        let at = |l: f32| p(u.pos.x + (target.x - u.pos.x) * l / d, u.pos.y + (target.y - u.pos.y) * l / d);
        let own = (self.inside[self.cell(u.pos)] as usize).checked_sub(1);
        let sight = self.sight(u.pos, u.building, range);
        let mut len = 0.0;
        while len + STEP <= range {
            let q = at(len + STEP);
            if q.x < 0.0 || q.y < 0.0 || q.x >= self.map.w || q.y >= self.map.h {
                break;
            }
            let c = self.cell(q);
            let zone = self.wall_zone[c] as usize;
            let house = self.terrain[c] == Terrain::Building && self.building_at[c] != u.building.map_or(0, |b| b as u32 + 1);
            if self.wall_hp[c] > 0.0 && self.zones[zone].closed && own != Some(zone) || house || !sight.sees(q) {
                break;
            }
            len += STEP;
        }
        let end = at(len);
        let mut hit = Vec::new();
        self.zombies_near(at(len * 0.5), len * 0.5 + 2.0, |i, _| {
            if segment_dist(self.zombies[i].pos, u.pos, end) <= 2.0 {
                hit.push(i);
            }
            true
        });
        let mut kills = 0;
        for i in hit {
            let z = self.zombies[i];
            self.zombies[i].damage += self.vs_shield(&z, damage);
            kills += (self.zombies[i].damage >= self.max_hp(&z)) as u32;
        }
        self.fx.push(Fx::Shot(u.pos, end));
        kills
    }

    /// Inside an intact safe zone with someone living in it.
    pub fn supplied(&self, at: P) -> bool {
        let z = self.inside[self.cell(at)] as usize;
        z > 0 && !self.zones[z - 1].breached && self.zones[z - 1].people > 0
    }

    /// (nearest, farthest) reach of a gun before Radio Tower bonuses; None for traps.
    pub fn reach(&self, u: &Unit) -> Option<(f32, f32)> {
        if !u.kind.on_roof() {
            return None;
        }
        let w = &self.tune.weapons[u.kind as usize];
        let b = u.building.map(|b| &self.map.buildings[b]);
        let (area, height) = b.map_or((0.0, 0.0), |b| (b.area, b.height));
        let (min, max) = match u.kind {
            Kind::Garrison => (0.0, (30.0 + 2.625 * area.sqrt()).min(w.range)),
            // Height reaches further, and widens the blind spot.
            Kind::Sniper => (w.min_range + height.min(450.0), (w.range + 4.7 * height.min(450.0)) * [1.0, 1.73, 2.45, 3.46][u.level]),
            Kind::Mortar | Kind::FireMortar | Kind::GasMortar | Kind::Mlrs => (w.min_range, w.range + 2.0 * height.min(150.0)),
            _ => (w.min_range, w.range),
        };
        let boost = if self.roof_has(u.building, Ability::Range) { 1.4 } else { 1.0 };
        Some((min, max * boost))
    }

    pub(super) fn run_hazards(&mut self) {
        for i in 0..self.zombies.len() {
            let at = self.zombies[i].pos;
            if self.gassed(at) {
                self.zombies[i].stun = self.zombies[i].stun.max(0.5);
            }
        }
        // Damage twice a second.
        if self.tick % 10 == 0 && !self.hazards.is_empty() {
            let mut hazards = std::mem::take(&mut self.hazards);
            if self.has(Perk::FlammableGas) {
                let fires: Vec<(P, f32, f32, By)> = hazards.iter().filter_map(|h| if let Effect::Fire(dps, _) = h.effect { Some((h.at, h.radius, dps, h.by)) } else { None }).collect();
                for h in hazards.iter_mut().filter(|h| matches!(h.effect, Effect::Gas(_))) {
                    if let Some(&(_, _, dps, by)) = fires.iter().find(|f| f.0.dist(h.at) <= f.1 + h.radius) {
                        (h.effect, h.left, h.by) = (Effect::Fire(dps, 8.0), 8.0, by);
                    }
                }
            }
            let fire = |at: P, radius: f32| Blast { at, radius, damage: 0.0, delay: 0.0, hits_safe_zones: false, heavy: false, structure: 0.0, effect: Effect::Damage, by: By::Nobody, unit: None, from: None };
            let mut burning = Vec::new();
            for h in &hazards {
                let mut hit = Vec::new();
                self.zombies_near(h.at, h.radius, |z, _| {
                    hit.push(z);
                    true
                });
                match h.effect {
                    Effect::Fire(dps, _) => {
                        burning.push(Blast { from: h.wild.then_some((h.at, 0.0)), ..fire(h.at, h.radius) });
                        let mut kills = 0;
                        for &z in &hit {
                            let hp = self.max_hp(&self.zombies[z]);
                            let alive = self.zombies[z].damage < hp;
                            self.zombies[z].damage += dps * 0.5;
                            kills += (alive && self.zombies[z].damage >= hp) as u32;
                        }
                        self.credit(h.by, kills);
                        self.ignite(h.at, h.radius);
                    }
                    Effect::Cure(_) => {
                        let kills = self.ash(hit);
                        self.credit(h.by, kills);
                    }
                    _ => {}
                }
            }
            if !burning.is_empty() {
                let mut civs = std::mem::take(&mut self.civs);
                civs.retain(|c| !burning.iter().any(|b| self.blast_kills(b, c.pos)));
                self.civs = civs;
                let mut officers = std::mem::take(&mut self.officers);
                officers.iter_mut().for_each(|o| o.dead |= burning.iter().any(|b| self.blast_kills(b, o.pos)));
                self.officers = officers;
            }
            self.hazards = hazards;
        }
        for h in &mut self.hazards {
            h.left -= DT;
        }
        self.hazards.retain(|h| h.left > 0.0);
    }

    pub(super) fn credit(&mut self, by: By, kills: u32) {
        match by {
            By::Unit(u) => {
                if let Some(u) = self.units.get_mut(u) {
                    u.kills += kills;
                }
            }
            By::Tally(row) => self.tally[row] += kills,
            By::Vehicle(k) => {
                self.tally[3] += kills;
                self.vehicle_kills[k as usize] += kills;
            }
            By::Nobody => {}
        }
    }

    /// Kills the zombies `hit` and everything within 5 m of one that dies. Returns how many.
    pub(super) fn ash(&mut self, mut hit: Vec<usize>) -> u32 {
        let mut kills = 0;
        const SPREAD: f32 = 5.0;
        let mut seen = vec![false; self.zombies.len()];
        hit.iter().for_each(|&z| seen[z] = true);
        while let Some(z) = hit.pop() {
            kills += (self.zombies[z].damage < self.max_hp(&self.zombies[z])) as u32;
            self.zombies[z].damage = f32::MAX;
            self.zombies_near(self.zombies[z].pos, SPREAD, |n, _| {
                if !seen[n] {
                    seen[n] = true;
                    hit.push(n);
                }
                true
            });
        }
        kills
    }

    pub fn gassed(&self, at: P) -> bool {
        self.hazards.iter().any(|h| matches!(h.effect, Effect::Gas(_)) && h.at.dist(at) <= h.radius)
    }

    /// Light oil slicks touched by fire; it spreads at 100 m/s.
    pub(super) fn ignite(&mut self, at: P, radius: f32) {
        for u in &mut self.units {
            if u.kind == Kind::Oil && !u.dead && u.fuse.is_none() && u.pos.dist(at) <= radius + CELL * 0.5 {
                u.fuse = Some(CELL / 100.0);
            }
        }
    }

    /// Does a standing wall or closed gate lie between the two points?
    fn walled_off(&self, a: P, b: P) -> bool {
        let n = (a.dist(b) / CELL).ceil() as u32;
        (1..n).any(|i| {
            let t = i as f32 / n as f32;
            self.wall_hp[self.cell(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t))] > 0.0
        })
    }

    pub(super) fn fire_officers(&mut self) {
        // How close a zombie gets before a foot soldier backs away, and how fast they step back.
        const RETREAT_FROM: f32 = 25.0;
        const RETREAT_SPEED: f32 = 4.0;
        let mut officers = std::mem::take(&mut self.officers);
        // One officer to a cell: the others fan out instead of piling up.
        let mut taken: std::collections::HashSet<usize> = officers.iter().map(|o| self.cell(o.pos)).collect();
        for o in &mut officers {
            // Stun gas freezes friends too: no walking, no shooting.
            if self.gassed(o.pos) {
                continue;
            }
            let c = self.cell(o.pos);
            // Guards walk to the nearest wall under attack and stop about 12 m short of it, after
            // coming back in if they were out hunting. Hunters close in on the horde to about 40 m.
            let hunts = self.hunts(o.station);
            let guard = !hunts && o.station > 0;
            let called_in = guard && self.inside[c] == 0;
            let (field, stop) = if hunts {
                (&self.to_horde, steps(40.0))
            } else if called_in {
                (&self.to_home, 0)
            } else if guard {
                (&self.to_attack, 4 * STRAIGHT)
            } else {
                (&self.to_attack, UNREACHED)
            };
            // Only hunters and those coming home go through gates.
            let pass = |b: usize| if hunts || called_in { self.officer_open(b) } else { self.walkable(b) };
            // A zombie that can get at them comes first: back away from the nearest one, still firing.
            let mut threat: Option<(f32, P)> = None;
            self.zombies_near(o.pos, RETREAT_FROM, |i, d| {
                if threat.is_none_or(|t| d < t.0) && !self.walled_off(o.pos, self.zombies[i].pos) {
                    threat = Some((d, self.zombies[i].pos));
                }
                true
            });
            if let Some((mut far, z)) = threat {
                // The next cell that is furthest from it, which also takes them round corners.
                let mut to = None;
                self.neighbors(c, |_, b| pass(b) && !taken.contains(&b), |n| {
                    let d = self.center(n).dist(z);
                    if d > far {
                        (far, to) = (d, Some(n));
                    }
                });
                if let Some(n) = to {
                    taken.insert(n);
                    o.pos = self.advance(o.pos, self.center(n), RETREAT_SPEED * DT, |_, b| pass(b));
                }
            } else if field.len() > c && field[c] != UNREACHED && field[c] > stop {
                // Coming home they file past each other, or the first one in would plug the gate.
                if let Some(n) = self.downhill(c, field, false, |_, b| pass(b) && (called_in || !taken.contains(&b))) {
                    taken.insert(n);
                    o.pos = self.advance(o.pos, self.center(n), 13.0 * DT, |_, b| pass(b));
                }
            }
            o.cooldown -= DT;
            if o.cooldown > 0.0 {
                continue;
            }
            let (range, hit, damage) = match o.station {
                0 => (self.tune.para_range, 1.0, self.tune.para_damage),
                loadout::MILITIA => (120.0, 0.7, 4.0),
                _ => (120.0, 0.85, 5.0),
            };
            let mut best = None;
            let mut best_d = f32::MAX;
            self.zombies_near(o.pos, range, |i, d| {
                if d < best_d && self.line_of_sight(o.pos, self.zombies[i].pos, None) {
                    best = Some(i);
                    best_d = d;
                }
                true
            });
            o.cooldown = self.tune.officer_reload / self.rallied(o.pos);
            // Police hit 85% of the time, militia 70%, paratroopers always.
            if let Some(i) = best.filter(|_| hit >= 1.0 || self.rng.f() < hit) {
                let z = self.zombies[i];
                self.zombies[i].damage += self.vs_shield(&z, damage);
                if self.zombies[i].damage >= self.max_hp(&z) {
                    // Only the shot that drops it counts, not the others this step.
                    if z.damage < self.max_hp(&z) {
                        let slot = match o.station {
                            0 => 1,
                            loadout::MILITIA => 2,
                            loadout::SEEK => 4,
                            _ => 0,
                        };
                        self.tally[slot] += 1;
                    }
                    self.fx.push(Fx::Shot(o.pos, self.zombies[i].pos));
                }
            }
        }
        self.officers = officers;
    }

    pub(super) fn explode(&mut self) {
        let mut i = 0;
        while i < self.blasts.len() {
            self.blasts[i].delay -= DT;
            if self.blasts[i].delay > 0.0 {
                i += 1;
                continue;
            }
            let mut b = self.blasts.swap_remove(i);
            if let Effect::Fire(dps, t) = b.effect {
                if self.has(Perk::HotterFire) {
                    (b.effect, b.radius) = (Effect::Fire(dps * 1.5, t), b.radius * 1.25);
                }
            }
            self.fx.push(Fx::Boom(b.at, b.radius));
            // Only the nuke: it also takes every vehicle and flyer under it.
            if b.hits_safe_zones {
                self.vehicles.retain(|v| v.away > 0.0 || v.pos.dist(b.at) > b.radius);
            }
            let cloud = match b.effect {
                Effect::Damage => None,
                Effect::Fire(_, t) | Effect::Gas(t) | Effect::Cure(t) => Some(t),
            };
            if let Some(left) = cloud {
                self.hazards.push(Hazard { at: b.at, radius: b.radius, left, effect: b.effect, wild: b.automatic(), by: b.by });
                if matches!(b.effect, Effect::Fire(..)) {
                    self.ignite(b.at, b.radius);
                    self.light_fuel(b.at, b.radius);
                }
                continue;
            }
            self.ignite(b.at, b.radius);
            if self.has(Perk::GasBlasts) && !b.hits_safe_zones {
                self.hazards.push(Hazard { by: By::Nobody, wild: false, at: b.at, radius: b.radius, left: 6.0, effect: Effect::Gas(6.0) });
            }
            let mut hit = Vec::new();
            self.zombies_near(b.at, b.radius, |z, _| {
                hit.push(z);
                true
            });
            // A blast over the middle of a mosh pit breaks it up.
            self.pits.retain(|pit| pit.pos.dist(b.at) > b.radius);
            for z in hit {
                let alive = self.zombies[z].damage < self.max_hp(&self.zombies[z]);
                self.zombies[z].damage += b.damage;
                if alive && self.zombies[z].damage >= self.max_hp(&self.zombies[z]) {
                    self.credit(b.by, 1);
                }
            }
            let mut civs = std::mem::take(&mut self.civs);
            civs.retain(|c| !self.blast_kills(&b, c.pos));
            self.civs = civs;
            let mut officers = std::mem::take(&mut self.officers);
            officers.iter_mut().for_each(|o| o.dead |= self.blast_kills(&b, o.pos));
            self.officers = officers;
            if b.heavy {
                self.damage_structures(&b);
            } else {
                if b.structure > 0.0 && self.damage_bridges(&b) {
                    self.ways_changed();
                }
                if self.ultra() && b.automatic() {
                    self.wear_held(&b);
                }
            }
            self.light_fuel(b.at, b.radius);
        }
    }

    /// Fuel buildings touched by a blast or fire go up half a second later, zone or no zone.
    pub(super) fn light_fuel(&mut self, at: P, radius: f32) {
        let w = self.tune.weapons[tuning::FUEL];
        let gas = self.has(Perk::CollapseGas);
        for s in &mut self.specials {
            let poly = &self.map.buildings[s.building].poly;
            if s.ability == Ability::Explosive && !s.destroyed && (point_in(poly, at) || Self::edges(poly, true).any(|(p, q)| segment_dist(at, p, q) <= radius)) {
                (s.destroyed, s.active) = (true, false);
                if gas {
                    self.hazards.push(Hazard { by: By::Nobody, wild: false, at: s.pos, radius: s.radius, left: 8.0, effect: Effect::Gas(8.0) });
                }
                self.blasts.push(Blast { at: s.pos, radius: s.radius, damage: w.damage, delay: w.reload, hits_safe_zones: false, heavy: true, structure: w.damage, effect: Effect::Damage, by: By::Nobody, unit: None, from: None });
            }
        }
    }

    pub(super) fn damage_structures(&mut self, b: &Blast) {
        let mut broke = false;
        for i in 0..self.built.len() {
            let c = self.built[i];
            if self.wall_hp[c] > 0.0 && self.center(c).dist(b.at) <= b.radius {
                self.wall_hp[c] -= b.structure;
                if self.wall_hp[c] <= 0.0 {
                    self.breach(c);
                    broke = true;
                }
            }
        }
        if self.damage_bridges(b) {
            self.ways_changed();
        } else if broke {
            self.walls_changed();
        }
        self.damage_buildings(b);
    }

    /// True if one came down.
    pub(super) fn damage_bridges(&mut self, b: &Blast) -> bool {
        let mut broke = false;
        for i in 0..self.bridges.len() {
            let br = &self.bridges[i];
            if br.down || !br.cells.iter().any(|&c| self.center(c).dist(b.at) <= b.radius) {
                continue;
            }
            self.bridges[i].hp -= b.structure;
            if self.bridges[i].hp <= 0.0 {
                self.collapse(i);
                broke = true;
            }
        }
        broke
    }
}
