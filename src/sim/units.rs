//! Planning: placing, upgrading, orders and refunds.

use super::*;

/// How much more each further copy costs.
fn copy_step(kind: Kind) -> i32 {
    match kind {
        Kind::Mortar => 1,
        Kind::Howitzer => 200,
        _ => 0,
    }
}

impl Game {
    /// The first-stage checklist: a safe zone drawn, a gate in it, a garrison on a roof.
    pub fn starter_ticks(&self) -> [bool; 3] {
        [self.zones.iter().any(|z| z.closed), !self.gates.is_empty(), self.units.iter().any(|u| u.kind == Kind::Garrison)]
    }

    /// Why pressing Ready now is probably a mistake.
    pub fn ready_warning<'a>(&'a self) -> Option<&'static str> {
        let mut closed = self.zones.iter().filter(|z| z.closed).peekable();
        let gates_of = |z: &'a Zone| self.gates.iter().filter(|g| Self::edges(&z.poly, true).any(|(a, b)| segment_dist(g.at, a, b) <= 2.0 * CELL));
        if self.rules.has(Mutator::NoZones) {
            None
        } else if closed.peek().is_none() {
            Some("No safe zone, so nobody can be saved. Press Ready again to start anyway.")
        } else if closed.any(|z| gates_of(z).next().is_none()) {
            Some("A zone has no gate, so nobody can get in. Press Ready again to start anyway.")
        } else if self.zones.iter().filter(|z| z.closed).any(|z| gates_of(z).any(|g| g.level < z.level)) {
            Some("A gate is weaker than its wall and will fall first. Press Ready again to start anyway.")
        } else if self.under_goal() {
            Some("Under 4% of people are behind walls, too few to win. Press Ready again to start anyway.")
        } else {
            None
        }
    }

    /// Fewer people behind walls than a win needs.
    pub fn under_goal(&self) -> bool {
        (self.civs.iter().filter(|c| self.sheltered(c.pos)).count() as f32) < 0.04 * self.initial_civs as f32
    }

    pub fn upgrade_cost(u: &Unit) -> Option<i32> {
        if u.level >= 3 || !u.kind.on_roof() {
            return None;
        }
        Some(upgrade_price(u.kind, u.base, u.level))
    }

    /// Upgrade the unit or the wall under the cursor.
    pub fn upgrade(&mut self, at: P) -> Result<(), &'static str> {
        self.planning()?;
        if let Some(i) = self.gate_near(at, 10.0) {
            return self.upgrade_gate(i);
        }
        if let Some(i) = self.unit_near(at) {
            let list = Self::upgrade_cost(&self.units[i]).ok_or("Cannot upgrade further")?;
            let u = &self.units[i];
            let upgrades: i32 = (0..=u.level).map(|l| upgrade_price(u.kind, u.base, l)).sum();
            let cost = if list > 0 { self.price(u.kind, u.pos, u.base, upgrades) - u.paid } else { 0 };
            self.pay(cost)?;
            let u = &mut self.units[i];
            u.level += 1;
            u.paid += cost;
            u.ammo = magazine(&self.tune, u.kind, u.level);
            return Ok(());
        }
        let z = self.zone_at_wall(at).ok_or("Nothing to upgrade here")?;
        if self.zones[z].level >= 3 {
            return Err("Wall is already level 4");
        }
        let cost = wall_upgrade_price(self.zones[z].base);
        self.pay(cost)?;
        self.zones[z].level += 1;
        self.zones[z].paid += cost;
        self.rebuild_walls();
        Ok(())
    }

    pub fn unit_near(&self, at: P) -> Option<usize> {
        (0..self.units.len())
            .filter(|&i| !self.units[i].dead && (self.units[i].pos.dist(at) < 8.0 || self.units[i].building.is_some() && self.units[i].building == self.building_under(at)))
            .min_by(|&a, &b| self.units[a].pos.dist(at).total_cmp(&self.units[b].pos.dist(at)))
    }

    pub fn building_under(&self, at: P) -> Option<usize> {
        (self.building_at[self.cell(at)] as usize).checked_sub(1)
    }

    /// Price of placing `kind` at `at`, including the outside-a-safe-zone surcharge.
    pub fn quote_unit(&self, kind: Kind, at: P) -> Result<(i32, i32, P, Option<usize>), &'static str> {
        let c = self.cell(at);
        // Over the grey there is simply nothing: an empty reason is never shown.
        let building = match self.building_under(at).filter(|_| kind.on_roof()) {
            Some(b) if self.in_stage(b) => Some(b),
            None if kind.on_roof() && self.play[c] => return Err("Place it on a building"),
            None if !kind.on_roof() && self.play[c] => None,
            _ => return Err(""),
        };
        let pos = building.map_or(self.center(c), |b| self.map.buildings[b].center);
        if building.is_some() && self.units.iter().any(|u| u.building == building) {
            return Err("That roof is taken");
        }
        if !kind.on_roof() && !self.open_terrain(c) {
            return Err("Place it on a street");
        }
        if !kind.on_roof() && self.units.iter().any(|u| !u.kind.on_roof() && u.pos.dist(pos) < CELL * 0.9) {
            return Err("Already trapped");
        }
        let copies = self.units.iter().filter(|u| u.kind == kind).count() as i32;
        let list = self.tune.weapons[kind as usize].cost as i32;
        if kind.on_roof() && self.rules.has(Mutator::InsideWalls) && self.inside[self.cell(pos)] == 0 {
            return Err("Guns only inside safe zones");
        }
        let base = match kind {
            // By roof area, up to 15 times the smallest.
            Kind::Garrison => (list as f32 + 2.25 * self.map.buildings[building.unwrap()].area.sqrt()).min(15.0 * list as f32).round() as i32,
            _ => list + copy_step(kind) * copies,
        };
        let cost = self.price(kind, pos, base, 0);
        Ok((base, cost, pos, building))
    }

    pub fn place(&mut self, kind: Kind, at: P) -> Result<(), &'static str> {
        self.planning()?;
        let (base, cost, pos, building) = self.quote_unit(kind, at)?;
        self.pay(cost)?;
        // Cone weapons start out facing away from the middle of the map.
        let aim = (pos.y - self.map.h * 0.5).atan2(pos.x - self.map.w * 0.5);
        if kind == Kind::Spikes {
            let c = self.cell(pos);
            self.spikes[c] = true;
        }
        self.units.push(Unit {
            kind,
            pos,
            building,
            level: 0,
            base,
            paid: cost,
            aim,
            ammo: magazine(&self.tune, kind, 0),
            reloads: self.tune.weapons[kind as usize].outside,
            cooldown: 0.0,
            fuse: None,
            dead: false,
            kills: 0,
        });
        Ok(())
    }

    /// Corridor cost: $30 plus $7 a hectare of strip.
    pub fn corridor_cost(length: f32, width: f32) -> i32 {
        (30.0 + 7.0 * length * width / 10_000.0).round() as i32
    }

    /// Drag-paint placing: traps with a blast keep half a radius apart, so a sweep does not empty the purse.
    pub fn paint_place(&mut self, kind: Kind, at: P) -> Result<(), &'static str> {
        let gap = if matches!(kind, Kind::Mine | Kind::ChemMine | Kind::C4 | Kind::Napalm) { self.tune.weapons[kind as usize].radius * 0.5 } else { 0.0 };
        if self.units.iter().any(|u| u.kind == kind && u.pos.dist(at) < gap) {
            return Err("Too close to the last one");
        }
        self.place(kind, at)
    }

    /// Drag-paint upgrading: units only, each once per stroke (`done` holds their indices).
    pub fn paint_upgrade(&mut self, at: P, done: &mut Vec<usize>) -> Result<(), &'static str> {
        match self.unit_near(at) {
            Some(i) if !done.contains(&i) => {
                done.push(i);
                self.upgrade(at)
            }
            _ => Ok(()),
        }
    }

    /// Drag-paint refunding: units only, so a sweep never takes down walls.
    pub fn paint_refund(&mut self, at: P) -> Result<(), &'static str> {
        if self.unit_near(at).is_some() {
            self.refund(at)
        } else {
            Ok(())
        }
    }

    pub fn add_goal(&mut self, order: Order, from: P, to: P) -> Result<(), &'static str> {
        self.add_order(order, from, to, CORRIDOR_WIDTH)
    }

    /// `width` is the corridor's strip width; a Hold ignores it.
    pub fn add_order(&mut self, order: Order, from: P, to: P, width: f32) -> Result<(), &'static str> {
        self.planning()?;
        let (radius, cost) = match order {
            Order::Hold => {
                let r = from.dist(to).clamp(10.0, 200.0);
                (r, (r * 3.2).round() as i32)
            }
            Order::Corridor => (width * 0.5, Self::corridor_cost(from.dist(to), width)),
        };
        let (from, to) = (self.into_stage(from), self.into_stage(to));
        let dest = if order == Order::Hold { from } else { to };
        let d = self.cell(dest);
        if !self.open_terrain(d) {
            return Err("The end point must be on a street");
        }
        self.pay(cost)?;
        let field = self.goal_field(d);
        self.goals.push(Goal { order, from, to, radius, paid: cost, field });
        Ok(())
    }

    pub(super) fn goal_field(&mut self, dest: usize) -> Vec<u32> {
        let mut field = vec![UNREACHED; self.terrain.len()];
        self.flood(&mut field, std::iter::once(dest), UNREACHED - 1, |g, a, b| g.walkable(b) || g.gate[b] || g.gate[a] && g.open_terrain(b) && g.wall_hp[b] <= 0.0);
        field
    }

    /// Refund whatever is under the cursor: unit, gate, order, then wall.
    pub fn refund(&mut self, at: P) -> Result<(), &'static str> {
        self.planning()?;
        let l = self.locked;
        if let Some(i) = self.unit_near(at) {
            if i < l.units {
                return Err(LOCKED);
            }
            let u = self.units.remove(i);
            if u.kind == Kind::Spikes {
                let c = self.cell(u.pos);
                self.spikes[c] = false;
            }
            self.cash += u.paid;
            // The copies bought after it each become one place cheaper.
            let step = copy_step(u.kind);
            self.units[i..].iter_mut().filter(|o| o.kind == u.kind).for_each(|o| o.base -= step);
            self.reprice_units();
        } else if let Some(i) = self.vehicle_at(at, 75.0) {
            if i < l.vehicles {
                return Err(LOCKED);
            }
            self.cash += self.vehicles.remove(i).paid;
        } else if let Some(i) = self.gate_near(at, 10.0) {
            if i < l.gates {
                return Err(LOCKED);
            }
            self.sell_gate(i)?;
        } else if let Some(i) = self.goals.iter().position(|g| g.from.dist(at) < 15.0 || g.to.dist(at) < 15.0) {
            if i < l.goals {
                return Err(LOCKED);
            }
            self.cash += self.goals.remove(i).paid;
        } else if let Some(z) = self.zone_at_wall(at) {
            if z < l.zones {
                return Err(LOCKED);
            }
            let zone = self.zones.remove(z);
            self.cash += zone.paid;
            self.reprice_zones();
            // Gates on the removed wall are refunded too.
            let (kept, lost): (Vec<Gate>, Vec<Gate>) = self.gates.iter().copied().partition(|g| !self.gate_cells(g.at).is_empty());
            self.cash += lost.iter().map(|g| g.paid).sum::<i32>();
            self.gates = kept;
            self.rebuild_walls();
        } else {
            return Err("Nothing to refund here");
        }
        Ok(())
    }

    /// A zone went away: walls and land that were shared with it must be paid for now.
    // shortcut: removing a middle zone can split a cluster past the slot limit; check that when refunding if it matters.
    pub(super) fn reprice_zones(&mut self) {
        let old = std::mem::take(&mut self.zones);
        self.rebuild_walls();
        for mut z in old {
            let (base, land, _) = self.quote_wall(&z.poly, z.closed);
            let paid = base + z.level as i32 * wall_upgrade_price(base);
            self.cash -= paid - z.paid;
            (z.base, z.paid, z.land) = (base, paid, land);
            self.zones.push(z);
            self.rebuild_walls();
        }
    }

    pub fn refund_all(&mut self) {
        if self.phase != Phase::Planning {
            return;
        }
        if self.ultra() {
            return self.refund_unlocked();
        }
        self.sell_all();
        self.units.clear();
        self.vehicles.clear();
        self.zones.clear();
        self.gates.clear();
        self.goals.clear();
        self.spikes.fill(false);
        self.cash = self.base_cash;
        self.rebuild_walls();
    }

    // ---------------------------------------------------------------- battle
}
