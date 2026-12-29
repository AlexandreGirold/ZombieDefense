//! Planning: safe zone walls and gates.

use super::*;

impl Game {
    /// Cells along a segment, 4-connected so nothing slips through diagonally.
    pub(super) fn line_cells(&self, a: P, b: P, out: &mut Vec<usize>) {
        let steps = (a.dist(b) / (CELL * 0.25)).ceil().max(1.0) as usize;
        let mut last: Option<usize> = None;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let c = self.cell(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
            if let Some(l) = last {
                if l != c && l % self.gw != c % self.gw && l / self.gw != c / self.gw {
                    out.push((l / self.gw) * self.gw + c % self.gw);
                }
            }
            if last != Some(c) {
                out.push(c);
            }
            last = Some(c);
        }
    }

    pub fn edges(poly: &[P], closed: bool) -> impl Iterator<Item = (P, P)> + '_ {
        let n = poly.len();
        (0..if closed { n } else { n.saturating_sub(1) }).map(move |i| (poly[i], poly[(i + 1) % n]))
    }

    /// Cost, newly enclosed land and paid wall length of a would-be zone. Buildings along the outline
    /// are free wall, and so are walls already shared with a safe zone.
    pub fn quote_wall(&self, poly: &[P], closed: bool) -> (i32, f32, f32) {
        let mut length = 0.0;
        for (a, b) in Self::edges(poly, closed) {
            let steps = (a.dist(b) / 2.0).ceil().max(1.0) as usize;
            for i in 0..steps {
                let t = (i as f32 + 0.5) / steps as f32;
                let q = p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                let shared = closed && self.gate_cells(q).iter().any(|&c| self.zones[self.wall_zone[c] as usize].closed);
                if !matches!(self.terrain[self.cell(q)], Terrain::Building | Terrain::Rubble) && !shared {
                    length += a.dist(b) / steps as f32;
                }
            }
        }
        if !closed {
            return ((25.0 + 0.75 * length / 2.0).round() as i32, 0.0, length);
        }
        let mut land = 0.0;
        fill_poly(poly, 1.0 / CELL, self.gw, self.gh, |x, y| {
            let c = y * self.gw + x;
            if self.play[c] && self.terrain[c] != Terrain::Water && self.inside[c] == 0 {
                land += CELL * CELL;
            }
        });
        // Zones within 10 m share one land charge.
        let near = |a: &[P], b: &[P]| a.iter().any(|&q| point_in(b, q) || Self::edges(b, true).any(|(u, v)| segment_dist(q, u, v) <= 10.0));
        let old: f32 = self.zones.iter().filter(|z| z.closed && (near(poly, &z.poly) || near(&z.poly, poly))).map(|z| z.land).sum();
        ((100.0 + 0.75 * length / 2.0 + 0.5 * ((old + land).sqrt() - old.sqrt())).round() as i32, land, length)
    }

    pub fn coverage(&self) -> f32 {
        self.covered as f32 * CELL * CELL / self.walkable_land.max(1.0)
    }

    /// Safe zone slots in use; touching zones share one.
    pub fn zone_count(&self) -> usize {
        self.slots
    }

    pub(super) fn touches_zone(&self, poly: &[P]) -> bool {
        let mut cells = Vec::new();
        for (a, b) in Self::edges(poly, true) {
            self.line_cells(a, b, &mut cells);
        }
        cells.iter().any(|&c| self.gate_cells(self.center(c)).iter().any(|&n| self.zones[self.wall_zone[n] as usize].closed))
    }

    pub(super) fn planning(&self) -> Result<(), &'static str> {
        if self.phase == Phase::Planning {
            Ok(())
        } else {
            Err("Only during planning")
        }
    }

    pub(super) fn pay(&mut self, cost: i32) -> Result<(), &'static str> {
        if cost > self.cash {
            return Err("Not enough cash");
        }
        self.cash -= cost;
        Ok(())
    }

    pub fn add_wall(&mut self, poly: Vec<P>, closed: bool) -> Result<(), &'static str> {
        self.planning()?;
        if closed && self.rules.has(Mutator::NoZones) {
            return Err("No safe zones under this mutator");
        }
        if poly.len() < if closed { 3 } else { 2 } {
            return Err("Need more corners");
        }
        // Corners past the edge land on it.
        let poly: Vec<P> = poly.into_iter().map(|q| self.into_stage(q)).collect();
        let (cost, land, length) = self.quote_wall(&poly, closed);
        if closed && sides_cross(&poly) {
            return Err("The sides cross");
        }
        if closed {
            if self.zone_count() >= self.max_zones() && !self.touches_zone(&poly) {
                return Err("No safe zone slot left");
            }
            if self.coverage() + land / self.walkable_land > self.max_coverage() || area(&poly) < 50.0 {
                return Err("Over the max coverage (or too small)");
            }
        } else if length + self.zones.iter().filter(|z| !z.closed).map(|z| self.quote_wall(&z.poly, false).2).sum::<f32>() > self.max_line_wall() {
            return Err("Standalone walls are at their length cap");
        }
        self.pay(cost)?;
        self.zones.push(Zone { poly, closed, level: 0, paid: cost, base: cost, breached: false, people: 0, land });
        self.rebuild_walls();
        Ok(())
    }

    pub(super) fn rebuild_walls(&mut self) {
        self.breaches.clear();
        self.wall_hp.fill(0.0);
        self.cell_level.fill(0);
        self.wall_zone.fill(0);
        self.wall_zone2.fill(0);
        let mut group: Vec<usize> = (0..self.zones.len()).collect();
        self.gate.fill(false);
        self.inside.fill(0);
        let mut cells = Vec::new();
        let zones = self.zones.clone();
        // Largest first, so a nested zone keeps its own interior.
        let mut order: Vec<usize> = (0..zones.len()).collect();
        order.sort_by(|&a, &b| area(&zones[b].poly).total_cmp(&area(&zones[a].poly)));
        for zi in order {
            let z = &zones[zi];
            if z.closed {
                let (gw, gh) = (self.gw, self.gh);
                fill_poly(&z.poly, 1.0 / CELL, gw, gh, |x, y| self.inside[y * gw + x] = zi as u16 + 1);
            }
            cells.clear();
            for (a, b) in Self::edges(&z.poly, z.closed) {
                self.line_cells(a, b, &mut cells);
            }
            for &c in &cells {
                // Shared walls keep the strongest upgrade.
                if matches!(self.terrain[c], Terrain::Building | Terrain::Rubble) {
                    continue;
                }
                if z.closed {
                    for n in self.gate_cells(self.center(c)) {
                        let o = self.wall_zone[n] as usize;
                        if o != zi && zones[o].closed {
                            let (from, to) = (group[o], group[zi]);
                            group.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
                        }
                    }
                }
                let other = (self.wall_hp[c] > 0.0).then(|| self.wall_zone[c]).filter(|&o| o != zi as u16);
                if WALL_HP[z.level] >= self.wall_hp[c] {
                    self.wall_hp[c] = WALL_HP[z.level];
                    self.cell_level[c] = z.level as u8;
                    self.wall_zone[c] = zi as u16;
                    self.wall_zone2[c] = other.unwrap_or(zi as u16);
                } else if other.is_some() {
                    self.wall_zone2[c] = zi as u16;
                }
            }
        }
        self.slots = (0..zones.len()).filter(|&i| zones[i].closed).map(|i| group[i]).collect::<std::collections::HashSet<_>>().len();
        self.covered = (0..self.inside.len()).filter(|&c| self.inside[c] > 0 && self.play[c] && self.terrain[c] != Terrain::Water).count();
        for g in self.gates.clone() {
            for c in self.gate_cells(g.at) {
                self.gate[c] = true;
                (self.cell_level[c], self.wall_hp[c]) = (g.level as u8, WALL_HP[g.level]);
            }
        }
        self.built = (0..self.wall_hp.len()).filter(|&c| self.wall_hp[c] > 0.0).collect();
        self.update_specials();
        self.reprice_units();
        self.ways_changed();
    }

    /// Roof guns outside every safe zone cost 20% more, upgrades included.
    pub(super) fn surcharged(&self, pos: P, cost: i32) -> i32 {
        if self.inside[self.cell(pos)] == 0 {
            (cost as f32 * 1.2).round() as i32
        } else {
            cost
        }
    }

    /// What a unit costs in total where it stands: surcharge, minus a Budget building's 20% off placement.
    pub(super) fn price(&self, kind: Kind, pos: P, base: i32, upgrades: i32) -> i32 {
        let (full, placement) = if kind.on_roof() { (self.surcharged(pos, base + upgrades), self.surcharged(pos, base)) } else { (base, base) };
        let full = if self.coverage_by(Ability::Budget, pos) > 0 { full - (placement as f32 * 0.2).round() as i32 } else { full };
        let full = if kind.on_roof() && self.roof_has(self.building_under(pos), Ability::Discount) {
            (full as f32 * 0.4).round() as i32
        } else {
            full
        };
        if self.rules.has(Mutator::Recharging) { (full as f32 * 1.4).round() as i32 } else { full }
    }

    /// Walls moved: charge or return the surcharge. Cash may go negative until READY.
    pub(super) fn reprice_units(&mut self) {
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let upgrades: i32 = (0..u.level).map(|l| upgrade_price(u.kind, u.base, l)).sum();
            let price = self.price(u.kind, u.pos, u.base, upgrades);
            self.cash -= price - u.paid;
            self.units[i].paid = price;
        }
        self.reprice_ships();
    }

    pub(super) fn gate_cells(&self, at: P) -> Vec<usize> {
        let c = self.cell(at);
        let (x, y) = ((c % self.gw) as isize, (c / self.gw) as isize);
        let mut out = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (nx, ny) = (x + dx, y + dy);
                if nx >= 0 && ny >= 0 && (nx as usize) < self.gw && (ny as usize) < self.gh {
                    let n = ny as usize * self.gw + nx as usize;
                    if self.wall_hp[n] > 0.0 {
                        out.push(n);
                    }
                }
            }
        }
        out
    }

    pub(super) fn walls_changed(&mut self) {
        self.dirty = true;
        self.update_specials();
        // Broadcast calls people from much further than they would walk on their own.
        let broadcast = self.specials.iter().any(|s| s.active && s.ability == Ability::Broadcast);
        let reach = if broadcast { UNREACHED - 1 } else { steps(500.0) };
        let mut field = std::mem::take(&mut self.to_gate);
        let sources: Vec<usize> = (self.built.iter().copied())
            .filter(|&c| self.gate[c] && self.wall_hp[c] > 0.0)
            .filter(|&c| self.zones.get(self.wall_zone[c] as usize).is_some_and(|z| z.closed && !z.breached))
            .collect();
        // Walking away from the gate, i.e. towards the outside: the reverse of an entering step.
        // Breached interiors count as outside, so people there can fall back to an inner gate.
        let open = |g: &Game, a: usize, b: usize| {
            let z = g.inside[b] as usize;
            z == 0 || g.zones[z - 1].breached && !(g.gate[a] && z == g.wall_zone[a] as usize + 1)
        };
        // A broken zone's gates let people out again.
        let exit = |g: &Game, c: usize| g.gate[c] && g.zones[g.wall_zone[c] as usize].breached;
        self.flood(&mut field, sources.into_iter(), reach, |g, a, b| g.walkable(b) && open(g, a, b) || g.gate[b] && g.gate[a] || exit(g, b) || exit(g, a) && g.open_terrain(b) && g.wall_hp[b] <= 0.0);
        self.to_gate = field;
        // And how deep inside each spot is.
        let mut deep = std::mem::take(&mut self.from_gate);
        let doors: Vec<usize> = self.built.iter().copied().filter(|&c| self.gate[c] && self.wall_hp[c] > 0.0).collect();
        self.flood(&mut deep, doors.into_iter(), steps(60.0), |g, a, b| g.inside[b] > 0 && g.walkable(b) || g.gate[a] && g.gate[b]);
        self.from_gate = deep;
    }

    /// Ways opened or closed for good: works out the orders' fields again too. A broken wall only opens
    /// a way, and what the orders have stays right, so that is left to `walls_changed`.
    pub(super) fn ways_changed(&mut self) {
        self.walls_changed();
        for i in 0..self.goals.len() {
            let g = &self.goals[i];
            let dest = self.cell(if g.order == Order::Hold { g.from } else { g.to });
            self.goals[i].field = self.goal_field(dest);
        }
    }

    pub fn add_gate(&mut self, at: P) -> Result<(), &'static str> {
        self.planning()?;
        let c = self.gate_spot(at)?;
        self.pay(GATE_COST)?;
        self.gates.push(Gate { at: self.center(c), level: 0, paid: GATE_COST });
        self.rebuild_walls();
        Ok(())
    }

    pub(super) fn full_hp(&self, c: usize) -> f32 {
        WALL_HP[self.cell_level[c] as usize]
    }

    pub fn gate_near(&self, at: P, within: f32) -> Option<usize> {
        (0..self.gates.len()).filter(|&i| self.gates[i].at.dist(at) <= within).min_by(|&a, &b| self.gates[a].at.dist(at).total_cmp(&self.gates[b].at.dist(at)))
    }

    /// Health left and full health of the gate's weakest part.
    pub fn gate_hp(&self, i: usize) -> (f32, f32) {
        let at = self.gates[i].at;
        let c = self.cell(at);
        // A chewed-through cell stops being a gate, so look for the hole itself.
        if self.breaches.iter().any(|b| (b.x - at.x).abs() < CELL * 1.5 && (b.y - at.y).abs() < CELL * 1.5) {
            return (0.0, self.full_hp(c));
        }
        let (x, y) = (c % self.gw, c / self.gw);
        let near = (y.saturating_sub(1)..(y + 2).min(self.gh)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(self.gw)).map(move |x| y * self.gw + x));
        let left = near.filter(|&n| self.gate[n]).map(|n| self.wall_hp[n].max(0.0)).fold(self.full_hp(c), f32::min);
        (left, self.full_hp(c))
    }

    /// Price of the gate's next level.
    pub fn gate_upgrade_cost(&self, i: usize) -> Option<i32> {
        GATE_UPGRADE.get(self.gates[i].level).copied()
    }

    /// Health of a gate or wall at `level` (0 to 3).
    pub fn level_hp(level: usize) -> f32 {
        WALL_HP[level.min(3)]
    }

    pub fn upgrade_gate(&mut self, i: usize) -> Result<(), &'static str> {
        self.planning()?;
        let cost = self.gate_upgrade_cost(i).ok_or("Gate is already level 4")?;
        self.pay(cost)?;
        let g = &mut self.gates[i];
        (g.level, g.paid) = (g.level + 1, g.paid + cost);
        self.rebuild_walls();
        Ok(())
    }

    pub fn sell_gate(&mut self, i: usize) -> Result<(), &'static str> {
        self.planning()?;
        self.cash += self.gates.remove(i).paid;
        self.rebuild_walls();
        Ok(())
    }

    /// Unit vector along the wall a gate sits in.
    pub fn gate_dir(&self, at: P) -> P {
        let edge = self.zones.iter().flat_map(|z| Self::edges(&z.poly, z.closed)).min_by(|a, b| segment_dist(at, a.0, a.1).total_cmp(&segment_dist(at, b.0, b.1)));
        edge.map_or(p(1.0, 0.0), |(a, b)| p((b.x - a.x) / a.dist(b).max(0.1), (b.y - a.y) / a.dist(b).max(0.1)))
    }

    /// Every spot along the walls that takes a gate.
    pub fn gate_spots(&self) -> Vec<P> {
        let mut out = Vec::new();
        for (a, b) in self.zones.iter().flat_map(|z| Self::edges(&z.poly, z.closed)) {
            let n = (a.dist(b) / CELL).ceil().max(1.0) as usize;
            for i in 0..=n {
                let t = i as f32 / n as f32;
                if let Ok(c) = self.gate_spot(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)) {
                    out.push(self.center(c));
                }
            }
        }
        out
    }

    /// Where a gate clicked at `at` goes: there, or the nearest spot within 15 m that takes one.
    pub fn gate_snap(&self, at: P) -> P {
        match self.gate_spot(at) {
            Ok(_) | Err("There is already a gate here") => at,
            Err(_) => self.gate_spots().into_iter().filter(|q| q.dist(at) <= 15.0).min_by(|a, b| a.dist(at).total_cmp(&b.dist(at))).unwrap_or(at),
        }
    }

    /// The wall cell a gate clicked at `at` would sit on, or why there can't be one.
    pub fn gate_spot(&self, at: P) -> Result<usize, &'static str> {
        let cells = self.gate_cells(at);
        let Some(&c) = cells.iter().min_by(|a, b| self.center(**a).dist(at).total_cmp(&self.center(**b).dist(at))) else {
            // The line may be there with no wall built, where a building or rubble stands.
            let on_line = self.zones.iter().flat_map(|z| Self::edges(&z.poly, z.closed)).any(|(a, b)| segment_dist(at, a, b) <= CELL * 1.5);
            return Err(match self.terrain[self.cell(at)] {
                Terrain::Building if on_line => "This part runs through a building",
                Terrain::Rubble if on_line => "This part runs through rubble",
                _ => "Click on a wall",
            });
        };
        if self.gate[c] {
            return Err("There is already a gate here");
        }
        let q = self.center(c);
        let zone = &self.zones[self.wall_zone[c] as usize];
        let Some((a, b)) = Self::edges(&zone.poly, zone.closed).min_by(|a, b| segment_dist(q, a.0, a.1).total_cmp(&segment_dist(q, b.0, b.1))) else {
            return Err("Click on a wall");
        };
        let long = a.dist(b);
        if long < MIN_GATE_WALL {
            return Err("Gates need a wall at least 20 m long");
        }
        // Open ground across the gate's whole width (3 cells), on the wall and on both sides of it.
        let (dx, dy) = ((b.x - a.x) / long, (b.y - a.y) / long);
        let along = (q.x - a.x) * dx + (q.y - a.y) * dy;
        for t in [-1.5, -0.5, 0.5, 1.5].map(|k| along + k * CELL) {
            for side in [-5.0, 0.0, 5.0] {
                let s = p(a.x + dx * t - dy * side, a.y + dy * t + dx * side);
                let n = self.cell(s);
                if t < 0.0 || t > long {
                    return Err("Too close to a corner");
                }
                match self.terrain[n] {
                    Terrain::Building => return Err("A building is in the way"),
                    Terrain::Rubble => return Err("Rubble is in the way"),
                    Terrain::Water => return Err("No gates on water"),
                    _ => {}
                }
                if !self.play[n] || side != 0.0 && self.wall_hp[n] > 0.0 && !self.gate[n] {
                    return Err("No open ground on both sides");
                }
            }
        }
        Ok(c)
    }

    /// The zone whose wall is under `at`.
    pub(super) fn zone_on_wall(&self, at: P) -> Option<usize> {
        self.gate_cells(at).first().map(|&c| self.wall_zone[c] as usize)
    }

    /// As above, or the zone `at` is inside of.
    pub(super) fn zone_at_wall(&self, at: P) -> Option<usize> {
        self.zone_on_wall(at).or_else(|| (self.inside[self.cell(at)] as usize).checked_sub(1))
    }
}
