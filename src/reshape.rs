//! What changes the shape of things: dragged wall corners, and buildings that fall.

use super::*;

const DEMOLITION_HEIGHT: f32 = 60.0;
/// Radius and seconds of the stun gas a falling building leaves (Collapse Gas).
const DUST: (f32, f32) = (60.0, 8.0);

impl Game {
    // ---------------------------------------------------------------- the stage edge

    /// `at`, or the nearest point of the stage when it is out in the grey.
    pub fn into_stage(&self, at: P) -> P {
        let at = self.clamp(at);
        let Some(poly) = self.stage_poly().filter(|_| !self.play[self.cell(at)]) else { return at };
        let edge = Self::edges(poly, true)
            .map(|(a, b)| {
                let t = (((at.x - a.x) * (b.x - a.x) + (at.y - a.y) * (b.y - a.y)) / a.dist(b).powi(2).max(1e-3)).clamp(0.0, 1.0);
                p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
            })
            .min_by(|a, b| a.dist(at).total_cmp(&b.dist(at)))
            .unwrap_or(at);
        self.nearest_cell(edge, at, |c| self.play[c]).unwrap_or(at)
    }

    /// The closest cell to `near` that passes, of the first ring around it that has one.
    pub(super) fn nearest_cell(&self, around: P, near: P, ok: impl Fn(usize) -> bool) -> Option<P> {
        let c = self.cell(around);
        let (x, y) = ((c % self.gw) as isize, (c / self.gw) as isize);
        (0..60).find_map(|r: isize| {
            (-r..=r)
                .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
                .filter(|&(dx, dy)| dx.abs().max(dy.abs()) == r && x + dx >= 0 && y + dy >= 0 && x + dx < self.gw as isize && y + dy < self.gh as isize)
                .map(|(dx, dy)| (y + dy) as usize * self.gw + (x + dx) as usize)
                .filter(|&n| ok(n))
                .map(|n| self.center(n))
                .min_by(|a, b| a.dist(near).total_cmp(&b.dist(near)))
        })
    }

    /// A drop or driver aimed into the grey goes to the closest open ground inside.
    pub(super) fn onto_ground(&self, at: P) -> P {
        if self.play[self.cell(at)] {
            return at;
        }
        self.nearest_cell(self.into_stage(at), at, |c| self.walkable(c)).unwrap_or(at)
    }

    /// Any part of the footprint inside the stage.
    pub(super) fn in_stage(&self, building: usize) -> bool {
        let b = &self.map.buildings[building];
        let mut any = self.play[self.cell(b.center)];
        fill_poly(&b.poly, 1.0 / CELL, self.gw, self.gh, |x, y| any |= self.play[y * self.gw + x]);
        any
    }

    // ---------------------------------------------------------------- falling buildings

    pub fn fallen(&self, building: usize) -> bool {
        self.building_dmg[building] == f32::INFINITY
    }

    /// The spec gives no figure: grows with height and footprint.
    fn building_hp(&self, i: usize) -> f32 {
        let b = &self.map.buildings[i];
        (150.0 + 3.0 * b.height + 5.0 * b.area.sqrt()).min(2000.0)
    }

    /// Heavy ordnance wears buildings down; our own guns spare the roofs we hold.
    pub(super) fn damage_buildings(&mut self, b: &Blast) {
        let held: std::collections::HashSet<usize> = if b.unit.is_some() && !self.ultra() { self.units.iter().filter(|u| !u.dead).filter_map(|u| u.building).collect() } else { Default::default() };
        let mut down = Vec::new();
        // The house right under the blast, if any: asking all 90,000 polygons took 3 ms a shell.
        let under = self.building_at[self.cell(b.at)] as usize;
        for (i, house) in self.map.buildings.iter().enumerate() {
            if house.center.dist(b.at) > b.radius && under != i + 1 || self.fallen(i) || held.contains(&i) {
                continue;
            }
            // The nuke (the one blast that reaches into safe zones) falls off to 800 at its edge.
            self.building_dmg[i] += if b.hits_safe_zones && under != i + 1 {
                b.structure + (800.0 - b.structure) * (house.center.dist(b.at) / b.radius).min(1.0)
            } else {
                b.structure
            };
            if self.building_dmg[i] >= self.building_hp(i) {
                down.push(i);
            }
        }
        for &i in &down {
            self.fell(i);
        }
        if down.is_empty() {
            return;
        }
        self.update_specials();
        if self.has(Perk::CollapseGas) {
            // A levelled district gets one cloud, not thousands.
            if down.len() > 8 {
                self.dust(b.at, b.radius);
            } else {
                for i in down {
                    self.dust(self.map.buildings[i].center, DUST.0);
                }
            }
        }
    }

    fn dust(&mut self, at: P, radius: f32) {
        self.hazards.push(Hazard { by: By::Nobody, wild: false, at, radius, left: DUST.1, effect: Effect::Gas(DUST.1) });
    }

    /// `damage` to one building; true if it came down.
    pub(super) fn wear(&mut self, i: usize, damage: f32) -> bool {
        self.building_dmg[i] += damage;
        let down = self.building_dmg[i] >= self.building_hp(i);
        if down {
            self.fell(i);
        }
        down
    }

    /// The footprint turns to rubble; whatever stood on the roof is gone. Streets are as before.
    fn fell(&mut self, i: usize) {
        self.building_dmg[i] = f32::INFINITY;
        self.ruins.push(i);
        let (gw, gh) = (self.gw, self.gh);
        fill_poly(&self.map.buildings[i].poly, 1.0 / CELL, gw, gh, |x, y| {
            let c = y * gw + x;
            if self.building_at[c] == i as u32 + 1 {
                self.building_at[c] = 0;
                if self.terrain[c] == Terrain::Building {
                    self.terrain[c] = Terrain::Rubble;
                }
            }
        });
        for u in &mut self.units {
            u.dead |= u.building == Some(i);
        }
        // A fuel building is left to `light_fuel`, which blows it up.
        for s in self.specials.iter_mut().filter(|s| s.building == i && s.ability != Ability::Explosive) {
            (s.destroyed, s.active) = (true, false);
        }
    }

    /// Controlled Demolition: the tower at `at` falls towards `to` and lies across the street.
    pub(super) fn demolish(&mut self, at: P, to: P) -> Result<(), &'static str> {
        let i = self.building_under(at).ok_or("Click a building")?;
        let b = &self.map.buildings[i];
        let (from, height, half) = (b.center, b.height, (b.area.sqrt() * 0.5).clamp(4.0, 20.0));
        if height < DEMOLITION_HEIGHT {
            return Err("Only towers of 60 m or more");
        }
        let d = to.dist(at);
        let (x, y) = if d > 1.0 { ((to.x - at.x) / d, (to.y - at.y) / d) } else { (1.0, 0.0) };
        let q = |along: f32, side: f32| p(from.x + x * along - y * side, from.y + y * along + x * side);
        let strip = [q(0.0, -half), q(height, -half), q(height, half), q(0.0, half)];
        self.fell(i);
        // A fuel building goes up whatever brought it down.
        self.light_fuel(from, 0.0);
        self.strips.push(strip);
        let (gw, gh) = (self.gw, self.gh);
        // Walls, gates and bridges stay standing.
        fill_poly(&strip, 1.0 / CELL, gw, gh, |x, y| {
            let c = y * gw + x;
            if self.terrain[c] == Terrain::Ground && self.wall_hp[c] <= 0.0 {
                self.terrain[c] = Terrain::Rubble;
            }
        });
        let crushed = |g: &Game, q: P| g.terrain[g.cell(q)] == Terrain::Rubble;
        let mut zombies = std::mem::take(&mut self.zombies);
        let before = zombies.len();
        zombies.retain(|z| !crushed(self, z.pos));
        self.kills += (before - zombies.len()) as u32;
        self.tally[11] += (before - zombies.len()) as u32;
        self.zombies = zombies;
        let mut civs = std::mem::take(&mut self.civs);
        civs.retain(|c| !crushed(self, c.pos));
        self.civs = civs;
        let mut officers = std::mem::take(&mut self.officers);
        officers.retain(|o| !crushed(self, o.pos));
        self.officers = officers;
        let mut rising = std::mem::take(&mut self.rising);
        rising.retain(|r| !crushed(self, r.1));
        self.rising = rising;
        self.rescue_drivers();
        if self.has(Perk::CollapseGas) {
            self.dust(q(height * 0.5, 0.0), DUST.0);
        }
        self.fx.push(Fx::Boom(q(height * 0.5, 0.0), height * 0.5));
        self.index_zombies();
        self.ways_changed();
        Ok(())
    }

    // ---------------------------------------------------------------- dragged corners

    /// What each zone would cost built in order (price without upgrades, land). Leaves no gates cut.
    fn wall_prices(&mut self) -> Vec<(i32, f32)> {
        let zones = std::mem::take(&mut self.zones);
        let gates = std::mem::take(&mut self.gates);
        self.rebuild_walls();
        let prices = zones
            .into_iter()
            .map(|z| {
                let (cost, land, _) = self.quote_wall(&z.poly, z.closed);
                self.zones.push(z);
                self.rebuild_walls();
                (cost, land)
            })
            .collect();
        self.gates = gates;
        prices
    }

    /// Drag corner `i` of zone `z` to `to`. Everything is charged by difference, so moving it back
    /// costs exactly nothing. A gate that no longer fits its wall is refunded.
    pub fn move_corner(&mut self, z: usize, i: usize, to: P) -> Result<(), &'static str> {
        self.planning()?;
        if z < self.locked.zones {
            return Err(LOCKED);
        }
        let zone = self.zones.get(z).filter(|zone| i < zone.poly.len()).ok_or("No corner there")?;
        let to = self.into_stage(to);
        let (n, closed, from) = (zone.poly.len(), zone.closed, zone.poly[i]);
        // Gates on the two walls that move keep their place along them.
        let ride = |g: P| {
            for j in [(i + n - 1) % n, (i + 1) % n] {
                let o = zone.poly[j];
                if (closed || j.abs_diff(i) == 1) && segment_dist(g, o, from) <= CELL * 1.5 {
                    let t = (((g.x - o.x) * (from.x - o.x) + (g.y - o.y) * (from.y - o.y)) / o.dist(from).powi(2).max(1e-3)).clamp(0.0, 1.0);
                    return p(o.x + (to.x - o.x) * t, o.y + (to.y - o.y) * t);
                }
            }
            g
        };
        let moved: Vec<Gate> = self.gates.iter().map(|&g| Gate { at: ride(g.at), ..g }).collect();
        let (zones, gates, cash) = (self.zones.clone(), self.gates.clone(), self.cash);
        let (slots, coverage) = (self.slots, self.coverage());
        let before = self.wall_prices();
        self.zones[z].poly[i] = to;
        let after = self.wall_prices();
        let mut walls = 0;
        for ((zone, old), new) in self.zones.iter_mut().zip(before).zip(after) {
            let base = zone.base + new.0 - old.0;
            let change = base - zone.base + zone.level as i32 * (wall_upgrade_price(base) - wall_upgrade_price(zone.base));
            (zone.base, zone.paid, zone.land) = (base, zone.paid + change, new.1);
            walls += change;
        }
        self.cash -= walls;
        self.gates.clear();
        self.rebuild_walls();
        for g in moved {
            match self.gate_spot(g.at) {
                Ok(c) => {
                    self.gates.push(Gate { at: self.center(c), ..g });
                    for c in self.gate_cells(self.center(c)) {
                        self.gate[c] = true;
                    }
                }
                Err(_) => self.cash += g.paid,
            }
        }
        self.rebuild_walls();
        let open: f32 = self.zones.iter().filter(|z| !z.closed).map(|z| self.quote_wall(&z.poly, false).2).sum();
        let locked = self.locked.gates.min(gates.len());
        let why = if self.gates.len() < locked || self.gates[..locked].iter().zip(&gates).any(|(a, b)| a.at.dist(b.at) > 0.1) {
            Some("That would move a locked gate")
        } else if closed && sides_cross(&self.zones[z].poly) {
            Some("The sides cross")
        } else if closed && area(&self.zones[z].poly) < 50.0 {
            Some("Zone too small")
        } else if self.slots > self.max_zones().max(slots) {
            Some("No safe zone slot left")
        } else if self.coverage() > self.max_coverage().max(coverage) {
            Some("Over the max coverage")
        } else if !closed && open > self.max_line_wall() {
            Some("Standalone walls are at their length cap")
        } else if walls > 0 && self.cash < 0 && self.cash < cash {
            // A surcharge alone may leave a debt until READY; longer walls may not.
            Some("Not enough cash")
        } else {
            None
        };
        if let Some(why) = why {
            (self.zones, self.gates) = (zones, gates);
            self.rebuild_walls();
            self.cash = cash;
            return Err(why);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        let mut g = Game::new(crate::sim::tests::test_map(), 100, 1);
        g.cash = 5000;
        g
    }

    fn square(x: f32, y: f32, s: f32) -> Vec<P> {
        vec![p(x, y), p(x + s, y), p(x + s, y + s), p(x, y + s)]
    }

    #[test]
    fn a_dragged_corner_round_trips_the_money() {
        let mut g = game();
        g.add_wall(square(60.0, 60.0, 120.0), true).unwrap();
        g.add_wall(square(180.0, 60.0, 80.0), true).unwrap();
        g.upgrade(p(60.0, 120.0)).unwrap();
        g.add_gate(p(120.0, 180.0)).unwrap();
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        let (cash, paid, gun) = (g.cash, g.zones[0].paid, g.units[0].paid);
        // Pull the corner in so the building is outside: surcharge charged.
        g.move_corner(0, 0, p(140.0, 140.0)).unwrap();
        assert!(g.units[0].paid > gun && g.zones[0].paid != paid && g.gates.len() == 1);
        g.move_corner(0, 0, p(60.0, 60.0)).unwrap();
        assert_eq!((g.cash, g.zones[0].paid, g.units[0].paid, g.gates.len()), (cash, paid, gun, 1));
    }

    #[test]
    fn a_bad_corner_move_changes_nothing_and_a_lost_gate_is_refunded() {
        let mut g = game();
        g.add_wall(square(10.0, 10.0, 260.0), true).unwrap();
        g.add_gate(p(120.0, 270.0)).unwrap();
        let (cash, poly, gates) = (g.cash, g.zones[0].poly.clone(), g.gates.clone());
        assert_eq!(g.move_corner(0, 2, p(590.0, 590.0)), Err("Over the max coverage"));
        g.cash = 0;
        assert_eq!(g.move_corner(0, 2, p(278.0, 278.0)), Err("Not enough cash"));
        g.cash = cash;
        assert_eq!((g.zones[0].poly.len(), g.zones[0].poly[2].x, g.gates.len()), (poly.len(), poly[2].x, gates.len()));
        // The gate's wall shrinks under 20 m.
        let paid = g.zones[0].paid;
        g.move_corner(0, 2, p(20.0, 270.0)).unwrap();
        assert!(g.gates.is_empty());
        assert_eq!(g.cash, cash + paid - g.zones[0].paid + GATE_COST);
    }

    #[test]
    fn the_stage_edge_never_refuses() {
        let mut map = crate::sim::tests::test_map();
        map.stages = vec![square(50.0, 50.0, 200.0)];
        let mut g = Game::new(map, 100, 1);
        g.cash = 5000;
        let q = g.into_stage(p(10.0, 150.0));
        assert!(g.playable(g.cell(q)) && q.dist(p(50.0, 150.0)) <= 3.0, "{q:?}");
        g.add_wall(vec![p(10.0, 60.0), p(100.0, 60.0), p(100.0, 150.0)], true).unwrap();
        assert!(g.playable(g.cell(g.zones[0].poly[0])));
        g.move_corner(0, 2, p(100.0, 590.0)).unwrap();
        assert!(g.zones[0].poly[2].y < 251.0);
        assert_eq!(g.quote_unit(Kind::Spikes, p(20.0, 20.0)).err(), Some(""));
        assert_eq!(g.quote_unit(Kind::Garrison, p(20.0, 20.0)).err(), Some(""));
        let drop = g.onto_ground(p(10.0, 150.0));
        assert!(g.walkable(g.cell(drop)));
        // A building the edge cuts through takes a gun, even clicked on its grey side.
        g.play.iter_mut().enumerate().for_each(|(c, v)| *v = (c % g.gw) as f32 * CELL >= 115.0);
        g.place(Kind::Garrison, p(104.0, 115.0)).unwrap();
    }

    /// The old refusal could only meet a spot within a cell of the edge.
    #[test]
    fn clearly_inside_is_always_playable_on_the_real_maps() {
        for text in [include_str!("../maps/paris.map"), include_str!("../maps/helsinki.map"), include_str!("../maps/kotka.map")] {
            let map = Map::parse(text).unwrap();
            for stage in 1..=map.stages.len() {
                let g = Game::new_stage(map.clone(), 10, 1, stage);
                let poly = g.stage_poly().unwrap();
                for y in (0..g.map.h as usize).step_by(17) {
                    for x in (0..g.map.w as usize).step_by(17) {
                        let q = p(x as f32, y as f32);
                        if point_in(poly, q) && Game::edges(poly, true).all(|(a, b)| segment_dist(q, a, b) > CELL) {
                            assert!(g.playable(g.cell(q)), "{} stage {stage} {q:?}", g.map.name);
                        }
                    }
                }
            }
        }
    }

    fn howitzer_shell(at: P, unit: Option<usize>) -> Blast {
        Blast { at, radius: 140.0, damage: 0.0, delay: 0.0, hits_safe_zones: false, heavy: true, structure: 600.0, effect: Effect::Damage, by: By::Nobody, unit, from: None }
    }

    #[test]
    fn shells_bring_buildings_down_but_spare_held_roofs() {
        let mut g = game();
        g.equipped[2][0] = Some(Item::Perk(Perk::CollapseGas));
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        g.damage_buildings(&howitzer_shell(p(150.0, 115.0), Some(0)));
        assert!(!g.fallen(0) && !g.units[0].dead);
        g.damage_buildings(&howitzer_shell(p(150.0, 115.0), None));
        let c = g.cell(p(115.0, 115.0));
        assert!(g.fallen(0) && g.units[0].dead && g.terrain[c] == Terrain::Rubble);
        assert!(!g.walkable(c) && g.building_under(p(115.0, 115.0)).is_none() && g.hazards.len() == 1);
        assert!(g.bolt_clear(p(80.0, 115.0), p(160.0, 115.0), None));
    }

    #[test]
    fn a_tower_is_toppled_across_the_street() {
        let mut map = crate::sim::tests::test_map();
        map.buildings[0].height = 70.0;
        let mut g = Game::new(map, 100, 1);
        g.sp = 5;
        g.equipped[1][0] = Some(Item::Card(Card::Demolition));
        g.buy(Card::Demolition).unwrap();
        assert_eq!(g.uses_left(Card::Demolition), 3);
        g.tune.card_waits = 1.0;
        g.start();
        let (at, to) = (p(115.0, 115.0), p(200.0, 115.0));
        assert!(g.use_card(Card::Demolition, at, to).is_err(), "not before 0:20");
        g.time = 21.0;
        g.zombies.clear();
        g.spawn_zombie(p(160.0, 115.0));
        g.use_card(Card::Demolition, at, to).unwrap();
        assert!(g.zombies.is_empty() && !g.walkable(g.cell(p(160.0, 115.0))) && g.walkable(g.cell(p(200.0, 115.0))));
        assert_eq!((g.uses_left(Card::Demolition), g.ruins.len()), (2, 1));
    }

    /// `cargo test --release collapse_time -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn collapse_time() {
        let mut map = Map::parse(include_str!("../maps/paris.map")).unwrap();
        map.add_elev(include_str!("../maps/paris.elev")).unwrap();
        let mut g = Game::new_stage(map, 6000, 7, 3);
        g.cash = 100_000;
        g.equipped[2][0] = Some(Item::Perk(Perk::CollapseGas));
        let tower = (0..g.map.buildings.len()).filter(|&i| g.play[g.cell(g.map.buildings[i].center)]).max_by(|&a, &b| g.map.buildings[a].height.total_cmp(&g.map.buildings[b].height)).unwrap();
        let at = g.map.buildings[tower].center;
        let around = [p(at.x - 60.0, at.y - 60.0), p(at.x + 60.0, at.y - 60.0), p(at.x + 60.0, at.y + 60.0)].to_vec();
        g.add_wall(around.clone(), true).unwrap();
        let t = std::time::Instant::now();
        g.move_corner(0, 0, p(at.x - 90.0, at.y - 60.0)).unwrap();
        println!("{} buildings, {}x{} cells; corner move {:?}", g.map.buildings.len(), g.gw, g.gh, t.elapsed());
        g.phase = Phase::Battle;
        let mut shelled = g.clone();
        let t = std::time::Instant::now();
        shelled.damage_buildings(&howitzer_shell(p(at.x + 300.0, at.y), None));
        println!("howitzer shell: {} fell in {:?}", shelled.ruins.len(), t.elapsed());
        g.time = 21.0;
        let t = std::time::Instant::now();
        g.demolish(at, p(at.x + 100.0, at.y)).unwrap();
        println!("demolition: {:?}", t.elapsed());
    }
}
