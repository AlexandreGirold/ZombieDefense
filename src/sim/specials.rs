//! Special buildings and their abilities.

use super::*;

impl Game {
    /// At most 2 per 1000 m cell: the largest, then one of another class. For the second, the class
    /// the map has fewest of goes first, or the small classes (Armory) would all be crowded out.
    pub(super) fn init_specials(&mut self) {
        let map = self.map.clone();
        let mut all = map.specials.clone();
        all.sort_by(|a, b| map.buildings[b.0].area.total_cmp(&map.buildings[a.0].area));
        all.retain(|s| self.play[self.cell(map.buildings[s.0].center)]);
        let cell = |i: usize| ((map.buildings[i].center.x / SPECIAL_CELL) as i32, (map.buildings[i].center.y / SPECIAL_CELL) as i32);
        let mut cells = std::collections::BTreeMap::<(i32, i32), Vec<(usize, Ability)>>::new();
        all.iter().for_each(|&s| cells.entry(cell(s.0)).or_default().push(s));
        let mut count = std::collections::HashMap::<&str, usize>::new();
        let mut picks: Vec<(usize, Ability)> = cells.values().map(|c| c[0]).collect();
        picks.iter().for_each(|s| *count.entry(s.1.class()).or_default() += 1);
        for c in cells.values() {
            let other = c.iter().filter(|s| s.1.class() != c[0].1.class() && s.0 != c[0].0);
            if let Some(&s) = other.min_by_key(|s| count.get(s.1.class()).copied().unwrap_or(0)) {
                *count.entry(s.1.class()).or_default() += 1;
                picks.push(s);
            }
        }
        picks.sort_by(|a, b| map.buildings[b.0].area.total_cmp(&map.buildings[a.0].area));
        for (building, ability) in picks {
            let radius = self.special_radius(ability, building);
            let active = ability == Ability::Explosive || ability.roof();
            self.specials.push(Special { building, ability, pos: map.buildings[building].center, radius, active, destroyed: false, pursue: true, timer: 0.0 });
        }
    }

    /// Area radius (blast radius for Explosive), growing with the stage's land area.
    pub(super) fn special_radius(&self, ability: Ability, building: usize) -> f32 {
        let t = ((self.walkable_land / 1e6 - 1.0) / 158.0).clamp(0.0, 1.0);
        let (lo, hi) = match ability {
            Ability::Broadcast | Ability::Supply => (600.0, 1500.0),
            Ability::RadioTower | Ability::CommandPost => (650.0, 1625.0),
            Ability::Budget => (300.0, 750.0),
            Ability::Repair | Ability::Airlift | Ability::Evacuate => (200.0, 500.0),
            Ability::Medic => (400.0, 1000.0),
            Ability::Police | Ability::Speed | Ability::Range | Ability::Discount => (0.0, 0.0),
            Ability::Militia => (250.0, 625.0),
            Ability::Explosive => {
                // A building's width is the square root of its footprint.
                return (self.tune.weapons[tuning::FUEL].radius + 4.0 * self.map.buildings[building].area.sqrt()).min(350.0);
            }
        };
        lo + (hi - lo) * t
    }

    /// Give special building `i` another ability of its class (planning only).
    pub fn set_ability(&mut self, i: usize, ability: Ability) -> Result<(), &'static str> {
        self.planning()?;
        let s = self.specials.get(i).ok_or("No special building")?;
        if ability.class() != s.ability.class() {
            return Err("Not an ability of this class");
        }
        let radius = self.special_radius(ability, s.building);
        (self.specials[i].ability, self.specials[i].radius) = (ability, radius);
        self.walls_changed();
        self.reprice_units();
        Ok(())
    }

    /// Is there a working `ability` building under this roof?
    pub fn roof_has(&self, building: Option<usize>, ability: Ability) -> bool {
        building.is_some_and(|b| self.specials.iter().any(|s| s.active && s.building == b && s.ability == ability))
    }

    pub(super) fn update_specials(&mut self) {
        let mut arming = Vec::new();
        for s in &mut self.specials {
            let pts = Self::outline(&self.map.buildings[s.building].poly);
            let enclosed = |z: &Zone| Self::enclosed(pts.iter().filter(|&&q| point_in(&z.poly, q)).count(), pts.len());
            let was = s.active;
            s.active = !s.destroyed && (s.ability == Ability::Explosive || s.ability.roof() || self.zones.iter().any(|z| z.closed && !z.breached && enclosed(z)));
            // Its zone has just been broken into.
            if s.ability == Ability::Militia && was && !s.active && !s.destroyed && self.phase == Phase::Battle {
                arming.push((s.pos, s.radius));
            }
        }
        for (at, radius) in arming {
            self.arm_civilians(at, radius, 0.35);
        }
    }

    /// Why special building `i` is not working, in words for the player.
    pub fn special_off(&self, i: usize) -> Option<String> {
        let s = &self.specials[i];
        if s.active {
            return None;
        }
        if s.destroyed {
            return Some("Destroyed".into());
        }
        let pts = Self::outline(&self.map.buildings[s.building].poly);
        let most = |breached| Self::covered(&pts, self.zones.iter().filter(|z| z.closed && z.breached == breached).map(|z| &z.poly[..])).iter().filter(|&&x| x).count();
        Some(if Self::enclosed(most(false), pts.len()) || Self::enclosed(most(true), pts.len()) {
            "Off: its safe zone is breached".into()
        } else if most(false) > 0 {
            format!("Off: {}% is outside the zone", Self::percent_out(most(false), pts.len()))
        } else {
            "Needs a safe zone around the whole building".into()
        })
    }

    /// Points every 3 m or less round a building's footprint, in order.
    pub fn outline(poly: &[P]) -> Vec<P> {
        Self::edges(poly, true)
            .flat_map(|(a, b)| {
                let steps = (a.dist(b) / CELL).ceil().max(1.0) as usize;
                (0..steps).map(move |k| p(a.x + (b.x - a.x) * k as f32 / steps as f32, a.y + (b.y - a.y) * k as f32 / steps as f32))
            })
            .collect()
    }

    /// Which of `pts` lie in the zone that holds the most of them.
    pub fn covered<'a>(pts: &[P], zones: impl Iterator<Item = &'a [P]>) -> Vec<bool> {
        zones
            .map(|z| pts.iter().map(|&q| point_in(z, q)).collect::<Vec<bool>>())
            .max_by_key(|m| m.iter().filter(|&&x| x).count())
            .unwrap_or_else(|| vec![false; pts.len()])
    }

    /// Less than 5% of the outline sticking out still counts as inside.
    pub fn enclosed(inside: usize, all: usize) -> bool {
        (all - inside) * 20 < all
    }

    pub fn percent_out(inside: usize, all: usize) -> usize {
        (100 - 100 * inside / all).max(1)
    }

    /// Turns `share` of the people within `radius` into militia; they leave the saved count. Returns how many.
    pub fn arm_civilians(&mut self, at: P, radius: f32, share: f32) -> usize {
        let near: Vec<usize> = (0..self.civs.len()).filter(|&i| self.civs[i].pos.dist(at) <= radius).collect();
        if near.is_empty() {
            return 0;
        }
        let n = ((near.len() as f32 * share).round() as usize).max(1);
        // From the back, so the indices still to remove stay put.
        for &i in near.iter().rev().take(n) {
            let c = self.civs.swap_remove(i);
            self.officers.push(Officer { pos: c.pos, cooldown: 1.0, dead: false, station: loadout::MILITIA, medic_used: false });
        }
        n
    }

    /// How many active `ability` buildings reach `at`.
    pub fn coverage_by(&self, ability: Ability, at: P) -> usize {
        self.specials.iter().filter(|s| s.active && s.ability == ability && s.pos.dist(at) <= s.radius).count()
    }

    /// Multiplier for a stacking bonus: `first` for one building, `extra` for each further one.
    pub fn bonus(&self, ability: Ability, at: P, first: f32, extra: f32) -> f32 {
        match self.coverage_by(ability, at) {
            0 => 1.0,
            n => 1.0 + first + extra * (n - 1) as f32,
        }
    }

    /// Open cell inside a zone closest to a building, where its officers appear.
    pub(super) fn doorstep(&self, building: usize) -> Option<P> {
        let at = self.map.buildings[building].center;
        let reach = (self.map.buildings[building].area.sqrt() / CELL) as isize + 8;
        let c = self.cell(at);
        let (x, y) = ((c % self.gw) as isize, (c / self.gw) as isize);
        // Each officer takes a spot of their own, so a squad does not look like one dot.
        let taken: std::collections::HashSet<usize> = self.officers.iter().map(|o| self.cell(o.pos)).collect();
        let mut best: Option<(bool, f32, P)> = None;
        for ny in (y - reach).max(0)..(y + reach).min(self.gh as isize) {
            for nx in (x - reach).max(0)..(x + reach).min(self.gw as isize) {
                let n = ny as usize * self.gw + nx as usize;
                let q = self.center(n);
                let rank = (taken.contains(&n), q.dist(at));
                if self.walkable(n) && self.inside[n] > 0 && best.map_or(true, |b| rank < (b.0, b.1)) {
                    best = Some((rank.0, rank.1, q));
                }
            }
        }
        best.map(|b| b.2)
    }

    pub(super) fn run_specials(&mut self) {
        for i in 0..self.specials.len() {
            let s = &mut self.specials[i];
            let period = match s.ability {
                Ability::Police => self.tune.police_period,
                Ability::Airlift | Ability::Evacuate => 1.0,
                _ => continue,
            };
            if !s.active {
                continue;
            }
            s.timer += DT;
            if s.timer < period - DT * 0.5 {
                continue;
            }
            s.timer = 0.0;
            let (pos, radius, building) = (s.pos, s.radius, s.building);
            if s.ability == Ability::Police {
                let station = i as u16 + 1;
                if self.officers.iter().filter(|o| o.station == station).count() < self.tune.police_cap {
                    if let Some(q) = self.doorstep(building) {
                        self.officers.push(Officer { pos: q, cooldown: 0.5, dead: false, station, medic_used: false });
                    }
                }
            } else {
                let mut civs = std::mem::take(&mut self.civs);
                let mut left = 5;
                civs.retain(|c| {
                    let zone = self.inside[self.cell(c.pos)] as usize;
                    let out = left > 0 && zone > 0 && !self.zones[zone - 1].breached && c.pos.dist(pos) <= radius;
                    left -= out as u32;
                    !out
                });
                self.airlifted += 5 - left;
                self.civs = civs;
            }
        }
        if self.tick % 20 == 0 && self.specials.iter().any(|s| s.active && s.ability == Ability::Repair) {
            for i in 0..self.built.len() {
                let c = self.built[i];
                if self.wall_hp[c] <= 0.0 {
                    continue;
                }
                let z = &self.zones[self.wall_zone[c] as usize];
                let n = self.coverage_by(Ability::Repair, self.center(c));
                if z.closed && !z.breached && n > 0 {
                    self.wall_hp[c] = (self.wall_hp[c] + 20.0 + 20.0 * n as f32).min(self.full_hp(c));
                }
            }
        }
        if self.tick % 10 == 3 && self.officers.iter().any(|o| o.station > 0) {
            let mut field = std::mem::take(&mut self.to_attack);
            let sources = self.attacked.clone();
            // Guards stay in their zone, and so does this field.
            self.flood(&mut field, sources.into_iter(), UNREACHED - 1, |g, _, b| g.inside[b] > 0 && g.walkable(b));
            self.to_attack = field;
        }
    }

    // ---------------------------------------------------------------- grid helpers
}
