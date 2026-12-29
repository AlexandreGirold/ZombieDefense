//! Making a game: a stage, its people, grant and badges.

use super::*;

/// Closes the yards: nobody can walk in or out, so whoever is put there (officers, paratroopers,
/// zombies, people) stays for good.
pub(super) fn fill_yards(terrain: &mut [Terrain], w: usize) {
    let n = terrain.len();
    let open = |t: Terrain| matches!(t, Terrain::Ground | Terrain::Bridge);
    let mut seen = vec![false; n];
    let mut area = Vec::new();
    for start in 0..n {
        if seen[start] || !open(terrain[start]) {
            continue;
        }
        seen[start] = true;
        area.clear();
        area.push(start);
        let (mut k, mut shore) = (0, false);
        while let Some(&c) = area.get(k) {
            k += 1;
            let x = c % w;
            // Four ways are enough: a diagonal step needs both of its sides open.
            for b in [(x > 0).then(|| c - 1), (x + 1 < w).then(|| c + 1), c.checked_sub(w), (c + w < n).then(|| c + w)].into_iter().flatten() {
                shore |= terrain[b] == Terrain::Water;
                if !seen[b] && open(terrain[b]) {
                    seen[b] = true;
                    area.push(b);
                }
            }
        }
        if area.len() < YARD && !shore {
            area.iter().for_each(|&c| terrain[c] = Terrain::Building);
        }
    }
}

/// People on stage 1, by its area: a tiny map would be lost at once under a big crowd.
pub fn civ_base(map: &Map) -> usize {
    let km2 = map.stages.first().map_or(map.w * map.h, |s| area(s)) / 1e6;
    // A wide open first stage (Kotka's, 2 km2) is far harder to hold than a district of the same crowd.
    let most = if km2 > 1.0 { tuning::OPEN_STAGE_ONE_PEOPLE } else { tuning::STAGE_ONE_PEOPLE_MAX };
    ((70_000.0 * km2) as usize).clamp(12_000, most)
}

pub fn starting_cash(civs: usize, tune: &Tuning) -> i32 {
    let (civs, half) = (civs as f64, tune.cash_half.max(1) as f64);
    (tune.cash_base as f64 + tune.cash_crowd as f64 * civs / (civs + half)).round() as i32
}

pub(super) fn grant(civs: usize, tune: &Tuning, rules: &Rules) -> i32 {
    (starting_cash(civs, tune) as f32 * tune.cash_multiplier.max(0.0) * rules.cash()).round() as i32
}

pub const BADGES: [&str; 8] = ["None", "Bronze", "Silver", "Gold", "Diamond", "Sapphire", "Emerald", "Ruby"];

/// The score each badge from Bronze up needs on this stage.
pub fn badge_steps(stage: usize) -> [f32; 7] {
    [
        [4.0, 8.0, 17.0, 25.0, 30.0, 35.0, 40.0],
        [4.0, 9.0, 20.0, 29.0, 35.0, 41.0, 46.0],
        [4.0, 11.0, 22.0, 33.0, 40.0, 46.0, 53.0],
        [4.0, 12.0, 25.0, 37.0, 44.0, 52.0, 59.0],
        [4.0, 13.0, 28.0, 41.0, 49.0, 57.0, 66.0],
        [4.0, 15.0, 30.0, 45.0, 54.0, 63.0, 72.0],
    ][stage.clamp(1, 6) - 1]
}

/// Badge name for a survival score in percent (SPEC Part 1).
pub fn stage_badge(score: f32, stage: usize) -> &'static str {
    BADGES[badge_steps(stage).iter().filter(|&&t| score >= t).count()]
}

impl Game {
    /// Stage 1.
    pub fn new(map: Map, civs: usize, seed: u64) -> Game {
        Game::new_stage(map, civs, seed, 1)
    }

    /// `civs` is the stage-1 population; later stages grow with their land area.
    pub fn new_stage(map: Map, civs: usize, seed: u64, stage: usize) -> Game {
        Game::ruled(map, civs, seed, stage, Rules::default())
    }

    /// A stage under a difficulty mode and mutators.
    pub fn ruled(map: Map, civs: usize, seed: u64, stage: usize, rules: Rules) -> Game {
        Game::build(Arc::new(map), civs, seed, stage, Tuning::default(), rules)
    }

    /// A stage opened on its own (city screen): it gets the earlier stages' cash too, as Next stage would.
    pub fn opened(map: Map, civs: usize, seed: u64, stage: usize, rules: Rules) -> Game {
        let mut g = Game::ruled(map, civs, seed, stage, rules);
        g.cash += g.earlier_cash;
        g.base_cash += g.earlier_cash;
        // At least one skill point more than the stage before, as "Next stage" gives.
        let base = g.sp_base.max(g.earlier_sp);
        (g.sp, g.sp_base) = (g.sp + base - g.sp_base, base);
        g
    }

    /// The map's `A` polygons, then the whole map.
    pub fn stage_count(&self) -> usize {
        self.map.stage_count()
    }

    /// Outline of the current stage; None on the last, which is the whole map.
    pub fn stage_poly(&self) -> Option<&[P]> {
        self.map.stages.get(self.stage - 1).map(Vec::as_slice)
    }

    pub fn playable(&self, c: usize) -> bool {
        self.play[c]
    }

    pub fn max_zones(&self) -> usize {
        MAX_ZONES + self.stage - 1 + if self.has(Perk::ExtraZones) { 3 } else { 0 }
    }

    /// Share of stage land that may be walled: 30% up to 1 km², 12% from 159 km².
    pub fn max_coverage(&self) -> f32 {
        MAX_COVERAGE - 0.18 * ((self.walkable_land / 1e6 - 1.0) / 158.0).clamp(0.0, 1.0)
    }

    pub fn max_line_wall(&self) -> f32 {
        MAX_LINE_WALL + 100.0 * (self.stage - 1) as f32
    }

    /// The next stage in planning, keeping what was built and the unspent cash. Call after a win.
    pub fn next_stage(&self) -> Option<Game> {
        if self.stage >= self.stage_count() {
            return None;
        }
        let mut g = Game::build(self.map.clone(), self.civ_base, self.seed, self.stage + 1, self.tune.clone(), self.rules);
        g.cash += self.cash;
        // Skill points are a fresh pool each stage, at least one more than the last; the slots stay.
        let base = g.sp_base.max(self.sp_base + 1);
        (g.sp, g.sp_base) = (g.sp + base - g.sp_base, base);
        (g.equipped, g.pursue) = (self.equipped, self.pursue);
        // A city's next window starts elsewhere: what was built moves with it.
        let (dx, dy) = (self.map.origin.x - g.map.origin.x, self.map.origin.y - g.map.origin.y);
        let moved = |q: P| p(q.x + dx, q.y + dy);
        let here = |g: &Game, i: usize| g.map.ids.binary_search(&self.map.building_id(i)).ok().or((!g.map.city).then_some(i));
        g.zones = self.zones.clone();
        g.zones.iter_mut().for_each(|z| {
            (z.breached, z.people) = (false, 0);
            z.poly.iter_mut().for_each(|q| *q = moved(*q));
        });
        g.gates = self.gates.clone();
        g.gates.iter_mut().for_each(|x| x.at = moved(x.at));
        g.goals = self.goals.clone();
        g.goals.iter_mut().for_each(|x| (x.from, x.to) = (moved(x.from), moved(x.to)));
        g.units = self.units.iter().filter(|u| !u.dead).cloned().collect();
        g.vehicles = self.vehicles.iter().filter(|v| v.kind == VKind::Battleship).cloned().collect();
        g.vehicles.iter_mut().for_each(|v| (v.ammo, v.rearm) = (self.tune.vehicles[VKind::Battleship as usize].ammo, 0.0));
        g.vehicles.iter_mut().for_each(|v| v.shift(moved));
        for i in 0..g.units.len() {
            g.units[i].pos = moved(g.units[i].pos);
            g.units[i].building = g.units[i].building.and_then(|b| here(&g, b));
        }
        for u in &mut g.units {
            (u.ammo, u.reloads, u.cooldown, u.fuse) = (magazine(&g.tune, u.kind, u.level), g.tune.weapons[u.kind as usize].outside, 0.0, None);
            u.kills = 0;
        }
        for i in 0..g.units.len() {
            if g.units[i].kind == Kind::Spikes {
                let c = g.cell(g.units[i].pos);
                g.spikes[c] = true;
            }
        }
        // Chosen abilities carry over (before rebuild_walls, which applies them).
        for s in &mut g.specials {
            if let Some(old) = self.specials.iter().find(|o| self.map.building_id(o.building) == g.map.building_id(s.building)) {
                (s.ability, s.pursue) = (old.ability, old.pursue);
            }
        }
        for i in 0..g.specials.len() {
            g.specials[i].radius = g.special_radius(g.specials[i].ability, g.specials[i].building);
        }
        g.rebuild_walls();
        if g.ultra() {
            g.locked = Locks { zones: g.zones.len(), gates: g.gates.len(), goals: g.goals.len(), units: g.units.len(), vehicles: g.vehicles.len() };
        }
        g.base_cash = g.cash
            + g.units.iter().map(|u| u.paid).sum::<i32>()
            + g.vehicles.iter().map(|v| v.paid).sum::<i32>()
            + g.zones.iter().map(|z| z.paid).sum::<i32>()
            + g.goals.iter().map(|o| o.paid).sum::<i32>()
            + g.gates.iter().map(|g| g.paid).sum::<i32>();
        Some(g)
    }

    /// Call after changing the `tune.cash_*` fields or `tune.skill_points`; other fields apply on their own.
    pub fn apply_tuning(&mut self) {
        let cash = grant(self.budget_civs, &self.tune, &self.rules);
        self.cash += cash - self.granted_cash;
        self.base_cash += cash - self.granted_cash;
        self.granted_cash = cash;
        self.sp = (self.sp + self.tune.skill_points).saturating_sub(self.granted_sp);
        self.granted_sp = self.tune.skill_points;
    }

    pub(super) fn build(map: Arc<Map>, civ_base: usize, seed: u64, stage: usize, tune: Tuning, rules: Rules) -> Game {
        let stage = stage.clamp(1, map.stage_count());
        // A whole city: only this stage's window of it.
        let map = if map.city && map.window_of != stage { Arc::new(map.full.as_ref().unwrap_or(&map).window(stage)) } else { map };
        let gw = (map.w / CELL).ceil() as usize;
        let gh = (map.h / CELL).ceil() as usize;
        let n = gw * gh;
        let s = 1.0 / CELL;
        let mut terrain = vec![Terrain::Ground; n];
        let mut building_at = vec![0u32; n];
        for poly in &map.water {
            fill_poly(poly, s, gw, gh, |x, y| terrain[y * gw + x] = Terrain::Water);
        }
        for poly in &map.land {
            fill_poly(poly, s, gw, gh, |x, y| terrain[y * gw + x] = Terrain::Ground);
        }
        for (i, b) in map.buildings.iter().enumerate() {
            fill_poly(&b.poly, s, gw, gh, |x, y| {
                terrain[y * gw + x] = Terrain::Building;
                building_at[y * gw + x] = i as u32 + 1;
            });
        }
        // A last row or column centred outside the map takes its neighbour's terrain, or rivers leak round the edge.
        for c in 0..n {
            if (c % gw) as f32 * CELL + CELL * 0.5 >= map.w {
                terrain[c] = terrain[c - 1];
            }
            if (c / gw) as f32 * CELL + CELL * 0.5 >= map.h {
                terrain[c] = terrain[c - gw];
            }
        }
        // Streets stay open even where footprints touch or overlap them.
        for r in &map.roads {
            fill_line(&r.pts, r.width.min(6.0), s, gw, gh, |x, y| {
                if terrain[y * gw + x] == Terrain::Building {
                    terrain[y * gw + x] = Terrain::Ground;
                }
            });
        }
        let mut bridges = Vec::new();
        for b in &map.bridges {
            let mut cells = Vec::new();
            fill_line(&b.pts, b.width.max(2.0 * CELL), s, gw, gh, |x, y| {
                let c = y * gw + x;
                if matches!(terrain[c], Terrain::Water | Terrain::Bridge) {
                    terrain[c] = Terrain::Bridge;
                    cells.push(c);
                } else {
                    terrain[c] = Terrain::Ground;
                }
            });
            if !cells.is_empty() {
                cells.sort_unstable();
                cells.dedup();
                let hp = (400.0 + cells.len() as f32 * 2.0).min(1500.0);
                bridges.push(Bridge { hp, max_hp: hp, down: false, cells });
            }
        }
        fill_yards(&mut terrain, gw);
        let mask = |stage: usize| match map.stages.get(stage - 1) {
            Some(poly) => {
                let mut m = vec![false; n];
                fill_poly(poly, s, gw, gh, |x, y| m[y * gw + x] = true);
                m
            }
            None => vec![true; n],
        };
        let land = |m: &[bool]| (0..n).filter(|&c| m[c] && terrain[c] != Terrain::Water).count();
        let play = mask(stage);
        // Grows with the land, more and more slowly.
        let first = land(&mask(1)).max(1) as f64;
        let people = |land: usize| {
            let r = land as f64 / first;
            (civ_base as f64 * r / (1.0 + (r - 1.0) * (civ_base as f64 / tuning::LATER_PEOPLE_LEVEL).min(1.0))).round().min(tuning::MOST_PEOPLE as f64) as usize
        };
        let civs = people(land(&play));
        let crowded = |civs: usize| (civs as f32 * rules.crowd()).round() as usize;
        let earlier: Vec<usize> = (1..stage).map(|k| crowded(people(land(&mask(k))))).collect();
        let earlier_cash = earlier.iter().map(|&c| grant(c, &tune, &rules)).sum();
        let extra = if rules.has(Mutator::NoZones) { 1.25 } else { 1.0 };
        let points = move |c: usize| (starting_sp(c) as f32 * extra).round() as u32 + (rules.veteran >= 1) as u32;
        // The fewest this stage may grant: one more than each stage before it did.
        let earlier_sp = earlier.iter().fold(0, |last, &c| points(c).max(last + 1)) + (stage > 1) as u32;
        let walkable_land = land(&play) as f32 * CELL * CELL;
        let (crowd, civs) = (civs, crowded(civs));
        let cash = grant(civs, &tune, &rules);
        let mut g = Game {
            building_dmg: vec![0.0; map.buildings.len()],
            blown: Default::default(),
            ruins: Vec::new(),
            strips: Vec::new(),
            map,
            gw,
            gh,
            terrain,
            building_at,
            sights: Default::default(),
            wall_hp: vec![0.0; n],
            cell_level: vec![0; n],
            wall_zone: vec![0; n],
            wall_zone2: vec![0; n],
            slots: 0,
            covered: 0,
            gate: vec![false; n],
            inside: vec![0; n],
            spikes: vec![false; n],
            zones: Vec::new(),
            breaches: Vec::new(),
            gates: Vec::new(),
            goals: Vec::new(),
            units: Vec::new(),
            bridges,
            civs: Vec::new(),
            zombies: Vec::new(),
            officers: Vec::new(),
            vehicles: Vec::new(),
            outbreaks: Vec::new(),
            rising: Vec::new(),
            part: 0,
            fell: None,
            blasts: Vec::new(),
            hazards: Vec::new(),
            fx: Vec::new(),
            phase: Phase::Planning,
            cash,
            sp: 0,
            loadout: [0; 19],
            used: [0; 19],
            equipped: loadout::default_slots(),
            sp_base: 0,
            pursue: true,
            to_horde: Vec::new(),
            to_home: Vec::new(),
            rallies: Vec::new(),
            drops: Vec::new(),
            time: 0.0,
            tick: 0,
            initial_civs: civs,
            walkable_land,
            kills: 0,
            tally: [0; TALLY.len()],
            vehicle_kills: [0; 8],
            dirty: true,
            rng: Rng::new(seed),
            specials: Vec::new(),
            airlifted: 0,
            attacked: Vec::new(),
            to_attack: vec![UNREACHED; n],
            prey: vec![UNREACHED; n],
            senses: Default::default(),
            sweep: Default::default(),
            to_gate: vec![UNREACHED; n],
            from_gate: vec![UNREACHED; n],
            zombies_at: vec![0; n],
            zombie_cells: Vec::new(),
            boomers: Vec::new(),
            bucket_start: Vec::new(),
            bucket_items: Vec::new(),
            stalled: 0.0,
            last_infection: 0.0,
            dying_out: false,
            pits: Vec::new(),
            pit_timer: 0.0,
            horde: None,
            stage,
            play,
            swim: vec![UNREACHED; n],
            swim_sweep: Default::default(),
            horde_sweep: Default::default(),
            home_sweep: Default::default(),
            built: Vec::new(),
            speeds: (tune.zombie_speed_min, tune.zombie_speed_max),
            civ_base,
            seed,
            rules,
            locked: Locks::default(),
            reserve: Vec::new(),
            budget_civs: civs,
            recharging: [0.0; 19],
            base_cash: cash,
            granted_cash: cash,
            earlier_cash,
            earlier_sp,
            granted_sp: tune.skill_points,
            tune,
        };
        g.populate(crowd);
        if rules.mode == Mode::Adaptive {
            g.reserve = g.civs.clone();
            g.civs.truncate(civs);
            g.initial_civs = civs;
        }
        g.init_specials(rules.has(Mutator::Landmark));
        g.sp_base = points(g.initial_civs);
        g.sp = g.sp_base + g.tune.skill_points;
        g
    }

    // ---------------------------------------------------------------- special buildings

    pub(super) fn populate(&mut self, count: usize) {
        // Crowds: cluster centres on streets, people scattered around them.
        let open: Vec<usize> = (0..self.terrain.len()).filter(|&c| self.play[c] && self.terrain[c] == Terrain::Ground).collect();
        if open.is_empty() {
            return;
        }
        // Only the largest connected area, so nobody is born in a sealed courtyard.
        let mut seen = vec![false; self.terrain.len()];
        let mut best: Vec<usize> = Vec::new();
        let mut field = vec![UNREACHED; self.terrain.len()];
        for &c in &open {
            if seen[c] {
                continue;
            }
            self.flood(&mut field, std::iter::once(c), UNREACHED - 1, |g, _, b| g.walkable(b));
            let comp: Vec<usize> = (0..field.len()).filter(|&i| field[i] != UNREACHED).collect();
            comp.iter().for_each(|&i| seen[i] = true);
            if comp.len() > best.len() {
                best = comp;
            }
            if best.len() * 2 > open.len() {
                break;
            }
        }
        let reachable: std::collections::HashSet<usize> = best.iter().copied().collect();
        let near_building: Vec<usize> = best
            .iter()
            .copied()
            .filter(|&c| {
                let q = self.center(c);
                [(-9.0, 0.0), (9.0, 0.0), (0.0, -9.0), (0.0, 9.0)]
                    .iter()
                    .any(|(dx, dy)| self.terrain[self.cell(p(q.x + dx, q.y + dy))] == Terrain::Building)
            })
            .collect();
        let seeds = if near_building.len() > 100 { &near_building } else { &best };
        let clusters: Vec<usize> = (0..(count / 12).max(1)).map(|_| seeds[(self.rng.f() * seeds.len() as f32) as usize % seeds.len()]).collect();
        let mut i = 0;
        while self.civs.len() < count {
            let c0 = self.center(clusters[i % clusters.len()]);
            i += 1;
            let q = p(c0.x + self.rng.range(-20.0, 20.0), c0.y + self.rng.range(-20.0, 20.0));
            let q = self.clamp(q);
            let c = self.cell(q);
            let pos = if reachable.contains(&c) { q } else { c0 };
            let off = p(self.rng.range(-1.0, 1.0), self.rng.range(-1.0, 1.0));
            self.civs.push(Civ { pos, off, dir: p(0.0, 0.0), panic: 0.0, goal: 0 });
        }
        // Outbreaks: three crowded spots far from each other.
        let mut picks: Vec<P> = vec![self.center(clusters[0])];
        while picks.len() < 3 {
            let next = clusters
                .iter()
                .map(|&c| self.center(c))
                .max_by(|a, b| {
                    let d = |q: &P| picks.iter().map(|o| o.dist(*q)).fold(f32::MAX, f32::min);
                    d(a).total_cmp(&d(b))
                })
                .unwrap();
            picks.push(next);
        }
        self.outbreaks = picks;
    }

    // ---------------------------------------------------------------- planning
}
