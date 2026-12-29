//! Vehicles: helicopter, gunship, medivac (fly), APC, tank, bulldozer, security bus (drive) and the
//! battleship (moored). Numbers live in `tuning.rs`. Zombies cannot hurt a vehicle and do not chase one.

use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Cells a driver may look at per path; a longer trip is finished by the next path.
const SEARCH_CELLS: usize = 40_000;

/// Battleship length and beam in metres, for placing and for the model.
pub const HULL: (f32, f32) = (150.0, 18.0);
const LAND: &str = "Hull touches land: needs 150 x 18 m of water";
/// Never shown: the ship slides back in, or there is nothing to place.
const OUT: &str = "out of the stage";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VKind {
    Helicopter,
    Apc,
    Tank,
    Gunship,
    Bulldozer,
    Bus,
    Medivac,
    Battleship,
}

impl VKind {
    /// The ones bought with skill points during the battle, in button order.
    pub const CARDS: [VKind; 7] = [VKind::Helicopter, VKind::Apc, VKind::Tank, VKind::Gunship, VKind::Bulldozer, VKind::Bus, VKind::Medivac];

    pub fn name(self) -> &'static str {
        ["Helicopter", "APC", "Tank", "Gunship", "Bulldozer", "Security Bus", "Medivac", "Battleship"][self as usize]
    }

    pub fn flies(self) -> bool {
        matches!(self, VKind::Helicopter | VKind::Gunship | VKind::Medivac)
    }

    pub fn carries(self) -> bool {
        matches!(self, VKind::Bus | VKind::Medivac)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stance {
    Pursue,
    Guard,
    Patrol,
}

impl Stance {
    pub fn name(self) -> &'static str {
        ["PURSUE", "GUARD", "PATROL"][self as usize]
    }
}

/// An APC carries three spare loads and takes 5 s to swap one in (the reference game).
const APC_RELOADS: u32 = 3;
const APC_RELOAD: f32 = 5.0;

#[derive(Clone)]
pub struct Vehicle {
    pub kind: VKind,
    pub pos: P,
    /// Where GUARD and PATROL are centred.
    pub post: P,
    pub stance: Stance,
    pub heading: f32,
    pub aim: Option<f32>,
    pub ammo: u32,
    /// Spare loads carried (helicopter, APC).
    pub reloads: u32,
    /// An APC loading at a safe zone: it gets its spare loads back.
    docked: bool,
    /// Driven off for good.
    gone: bool,
    pub passengers: u32,
    /// Not on the map yet, or gone to rearm, while above zero.
    pub away: f32,
    /// Reloading while above zero.
    pub rearm: f32,
    cooldown: f32,
    /// Seconds left on station (gunship), or spent loading (bus, medivac).
    clock: f32,
    /// Where it wants to be, and how long until it decides again.
    goal: P,
    think: f32,
    /// Way points for drivers, the next one last.
    path: Vec<P>,
    path_to: P,
    /// The way ends before the goal: from there, look again.
    cut: bool,
    patrol: f32,
    pub paid: i32,
}

impl Vehicle {
    /// The map's window moved: the same places under new numbers.
    pub fn shift(&mut self, moved: impl Fn(P) -> P) {
        (self.pos, self.post, self.goal, self.path_to) = (moved(self.pos), moved(self.post), moved(self.goal), moved(self.path_to));
        self.path.iter_mut().for_each(|q| *q = moved(*q));
    }
}

impl Vehicle {
    fn new(kind: VKind, pos: P, ammo: u32) -> Vehicle {
        Vehicle { kind, pos, post: pos, stance: Stance::Guard, heading: 0.0, aim: None, ammo, reloads: 0, docked: false, gone: false, passengers: 0, away: 0.0, rearm: 0.0, cooldown: 0.0, clock: 0.0, goal: pos, think: 0.0, path: Vec::new(), path_to: p(-1e9, 0.0), cut: false, patrol: 0.0, paid: 0 }
    }
}

impl Game {
    fn stats(&self, kind: VKind) -> crate::tuning::VStats {
        let s = self.tune.vehicles[kind as usize];
        // Loading starts and ends in different steps: a time of 0 from the control panel would never end.
        crate::tuning::VStats { rearm: s.rearm.max(DT), ..s }
    }

    /// People riding right now; they count as saved.
    pub fn riding(&self) -> u32 {
        self.vehicles.iter().map(|v| v.passengers).sum()
    }

    /// Seconds until a vehicle that is on its way, or left to rearm, is there.
    pub fn rearming(&self, kind: VKind) -> Option<f32> {
        let full = self.stats(kind).rearm;
        self.vehicles
            .iter()
            .filter(|v| v.kind == kind)
            .filter_map(|v| {
                let leaving = match kind {
                    VKind::Helicopter => v.ammo == 0 && v.reloads == 0,
                    VKind::Gunship => v.clock <= 0.0,
                    _ => false,
                };
                if v.away > 0.0 {
                    Some(v.away)
                } else {
                    leaving.then_some(full)
                }
            })
            .min_by(f32::total_cmp)
    }

    fn spare_loads(&self, kind: VKind) -> u32 {
        match kind {
            VKind::Helicopter => self.tune.heli_reloads,
            VKind::Apc => APC_RELOADS,
            _ => 0,
        }
    }

    /// Buy a vehicle in battle (the caller takes the skill points).
    pub(super) fn deploy(&mut self, kind: VKind, at: P) -> Result<(), &'static str> {
        let at = if kind.flies() { self.into_stage(at) } else { self.onto_ground(self.clamp(at)) };
        if !kind.flies() && !self.walkable(self.cell(at)) {
            return Err("Put it on open ground");
        }
        let s = self.stats(kind);
        let mut v = Vehicle::new(kind, at, s.ammo);
        v.reloads = self.spare_loads(kind);
        v.clock = if kind == VKind::Gunship { self.tune.gunship_station } else { 0.0 };
        v.away = if kind.carries() { self.tune.transport_arrival } else { self.arrival(kind) };
        self.vehicles.push(v);
        Ok(())
    }

    /// Why a hull at `at` on `heading` would not float, and how many cells are in the way.
    /// Every grid cell the rectangle touches must be water.
    fn aground(&self, at: P, heading: f32) -> (usize, &'static str) {
        let (s, c) = heading.sin_cos();
        let (l, b) = (HULL.0 * 0.5, HULL.1 * 0.5);
        let (ex, ey) = (c.abs() * l + s.abs() * b, s.abs() * l + c.abs() * b);
        // How far a cell's own square reaches along the hull's axes.
        let reach = CELL * 0.5 * (s.abs() + c.abs()) - 0.01;
        let span = |from: f32, to: f32| (from / CELL).floor() as isize..=((to - 0.01) / CELL).floor() as isize;
        let (mut blocked, mut bridge, mut outside) = (0, false, false);
        for y in span(at.y - ey, at.y + ey) {
            for x in span(at.x - ex, at.x + ex) {
                let (dx, dy) = ((x as f32 + 0.5) * CELL - at.x, (y as f32 + 0.5) * CELL - at.y);
                if (dx * c + dy * s).abs() >= l + reach || (dy * c - dx * s).abs() >= b + reach {
                    continue;
                }
                let on_map = x >= 0 && y >= 0 && (x as f32) * CELL < self.map.w && (y as f32) * CELL < self.map.h;
                match on_map.then(|| y as usize * self.gw + x as usize).filter(|&n| self.play[n]) {
                    Some(n) if self.terrain[n] == Terrain::Water => continue,
                    Some(n) => bridge |= self.terrain[n] == Terrain::Bridge,
                    None => outside = true,
                }
                blocked += 1;
            }
        }
        let why = if bridge { "The hull would hit a bridge" } else if outside { OUT } else { LAND };
        (blocked, why)
    }

    /// Heading for a battleship at `at`: the first that floats, else the closest to floating and why not.
    pub fn ship_berth(&self, at: P) -> (f32, Option<&'static str>) {
        let mut best = (usize::MAX, 0.0, "");
        for i in 0..36 {
            let heading = i as f32 * std::f32::consts::PI / 36.0;
            let (blocked, why) = self.aground(at, heading);
            if blocked == 0 {
                return (heading, None);
            }
            if blocked < best.0 {
                best = (blocked, heading, why);
            }
        }
        (best.1, Some(best.2))
    }

    /// Price and heading of a battleship at `at`: its whole hull must float.
    /// A hull that would stick out of the stage slides back in to the nearest place it floats.
    pub fn ship_spot(&self, at: P) -> P {
        let grey = !self.play[self.cell(at)];
        if !grey && self.ship_berth(at).1 != Some(OUT) {
            return at;
        }
        let around = (1..=17).flat_map(|r| (0..r * 6).map(move |a| (r as f32 * 9.0, a as f32 * std::f32::consts::TAU / (r * 6) as f32)));
        around
            .map(|(r, a)| p(at.x + r * a.cos(), at.y + r * a.sin()))
            .find(|&q| q.x >= 0.0 && q.y >= 0.0 && self.play[self.cell(q)] && self.terrain[self.cell(q)] == Terrain::Water && self.ship_berth(q).1.is_none())
            .unwrap_or(at)
    }

    pub fn quote_ship(&self, at: P) -> Result<(i32, f32), &'static str> {
        let at = self.ship_spot(at);
        let (heading, why) = self.ship_berth(at);
        if let Some(why) = why {
            return Err(match why {
                _ if !self.play[self.cell(at)] => "",
                OUT => LAND,
                why => why,
            });
        }
        let ships = self.vehicles.iter().filter(|v| v.kind == VKind::Battleship);
        if ships.clone().any(|v| v.pos.dist(at) < 40.0) {
            return Err("Too close to another ship");
        }
        Ok((self.ship_price(at, ships.count()), heading))
    }

    /// The `n`th ship (from 0) costs more; a Budget building takes 20% off.
    fn ship_price(&self, at: P, n: usize) -> i32 {
        let cost = self.stats(VKind::Battleship).cost as f32 + self.tune.battleship_step * n as f32;
        let off = if self.coverage_by(Ability::Budget, at) > 0 { 0.8 } else { 1.0 };
        let extra = if self.rules.has(super::Mutator::Recharging) { 1.4 } else { 1.0 };
        (cost * off * extra).round() as i32
    }

    /// Walls moved: charge or return the discount, as for units.
    pub(super) fn reprice_ships(&mut self) {
        let ships: Vec<usize> = (0..self.vehicles.len()).filter(|&i| self.vehicles[i].kind == VKind::Battleship).collect();
        for (n, i) in ships.into_iter().enumerate() {
            let price = self.ship_price(self.vehicles[i].pos, n);
            self.cash -= price - self.vehicles[i].paid;
            self.vehicles[i].paid = price;
        }
    }

    /// Ships lie outside every safe zone, so they wait like any gun out there.
    pub(super) fn delay_ships(&mut self) {
        let wait = self.tune.outside_delay;
        self.vehicles.iter_mut().filter(|v| v.kind == VKind::Battleship).for_each(|v| v.cooldown = wait);
    }

    pub fn place_ship(&mut self, at: P) -> Result<(), &'static str> {
        self.planning()?;
        let (cost, heading) = self.quote_ship(at)?;
        let at = self.ship_spot(at);
        self.pay(cost)?;
        let mut v = Vehicle::new(VKind::Battleship, at, self.stats(VKind::Battleship).ammo);
        (v.heading, v.paid) = (heading, cost);
        self.vehicles.push(v);
        Ok(())
    }

    pub fn vehicle_at(&self, at: P, radius: f32) -> Option<usize> {
        (0..self.vehicles.len())
            .filter(|&i| self.vehicles[i].away <= 0.0 && self.vehicles[i].pos.dist(at) <= radius)
            .min_by(|&a, &b| self.vehicles[a].pos.dist(at).total_cmp(&self.vehicles[b].pos.dist(at)))
    }

    /// Send a vehicle somewhere: GUARD and PATROL centre on that point from now on.
    pub fn order_vehicle(&mut self, i: usize, to: P) {
        let to = self.into_stage(to);
        if let Some(v) = self.vehicles.get_mut(i).filter(|v| v.kind != VKind::Battleship) {
            (v.post, v.goal, v.think) = (to, to, 1.0);
            if v.stance == Stance::Pursue {
                v.stance = Stance::Guard;
            }
        }
    }

    /// Shift+Q: the next behaviour for one vehicle, or for all of them.
    pub fn cycle_stance(&mut self, only: Option<usize>) {
        for (i, v) in self.vehicles.iter_mut().enumerate() {
            if only.map_or(true, |o| o == i) && v.kind != VKind::Gunship {
                v.stance = match v.stance {
                    Stance::Guard => Stance::Patrol,
                    Stance::Patrol => Stance::Pursue,
                    Stance::Pursue => Stance::Guard,
                };
                v.think = 0.0;
            }
        }
    }

    /// Cheapest way for a driver over streets, bridges and friendly gates; next point last.
    /// An unreachable or very far goal gives the way to the closest point found.
    pub fn drive_path(&self, from: P, to: P) -> Vec<P> {
        let (start, end) = (self.cell(from), self.cell(to));
        let w = self.gw as isize;
        let h = |c: usize| {
            let (dx, dy) = ((c as isize % w - end as isize % w).unsigned_abs() as u32, (c as isize / w - end as isize / w).unsigned_abs() as u32);
            STRAIGHT * dx.max(dy) + (nav::DIAGONAL - STRAIGHT) * dx.min(dy)
        };
        let pass = |_: usize, b: usize| self.walkable(b) || self.gate[b] && self.open_terrain(b);
        let mut came = std::collections::HashMap::<usize, (usize, u32)>::new();
        let mut open = BinaryHeap::new();
        came.insert(start, (start, 0));
        open.push(Reverse((h(start), start)));
        let (mut best, mut seen) = (start, 0);
        while let Some(Reverse((_, c))) = open.pop() {
            if h(c) < h(best) {
                best = c;
            }
            seen += 1;
            if c == end || seen > SEARCH_CELLS {
                break;
            }
            let g = came[&c].1;
            self.neighbors(c, pass, |n| {
                let diagonal = c % self.gw != n % self.gw && c / self.gw != n / self.gw;
                let cost = g + if diagonal { nav::DIAGONAL } else { STRAIGHT };
                if came.get(&n).map_or(true, |old| cost < old.1) {
                    came.insert(n, (c, cost));
                    // Counting the straight line double heads for the goal instead of looking all round: a fifth
                    // of the cells, for ways a tenth longer.
                    open.push(Reverse((cost + 2 * h(n), n)));
                }
            });
        }
        let mut path = Vec::new();
        while best != start {
            path.push(self.center(best));
            best = came[&best].0;
        }
        path
    }

    fn nearest_zombie(&self, from: P, within: f32) -> Option<P> {
        self.zombies
            .iter()
            .filter(|z| z.damage < self.max_hp(z))
            .map(|z| z.pos)
            .filter(|q| q.dist(from) <= within)
            .min_by(|a, b| a.dist(from).total_cmp(&b.dist(from)))
    }

    /// Where a fighting vehicle heads, by its behaviour.
    fn hunting_ground(&self, v: &mut Vehicle) -> P {
        match v.stance {
            Stance::Pursue => self.nearest_zombie(v.pos, f32::MAX).unwrap_or(v.pos),
            Stance::Guard if v.kind == VKind::Helicopter => self.nearest_zombie(v.post, self.tune.heli_guard_near).or_else(|| self.nearest_zombie(v.post, self.tune.heli_guard_far)).unwrap_or(v.post),
            Stance::Guard => self.nearest_zombie(v.post, self.tune.guard_radius).unwrap_or(v.post),
            Stance::Patrol => {
                let r = self.tune.patrol_radius;
                let point = |a: f32| self.clamp(p(v.post.x + r * a.cos(), v.post.y + r * a.sin()));
                if v.pos.dist(point(v.patrol)) < 25.0 || !v.kind.flies() && v.path.is_empty() && v.path_to.dist(point(v.patrol)) < 3.0 {
                    v.patrol += std::f32::consts::FRAC_PI_3;
                }
                point(v.patrol)
            }
        }
    }

    /// A free civilian is one who is not safe behind an intact wall.
    fn exposed(&self, q: P) -> bool {
        let z = self.inside[self.cell(q)] as usize;
        z == 0 || self.zones[z - 1].breached
    }

    /// The crowd worth driving to: many people, not too far. Counted by 30 m square in one pass: counting
    /// everyone again around 150 of them stopped a big city for 45 ms.
    fn crowd(&self, from: P) -> Option<P> {
        let (w, h) = self.bucket_dims();
        let mut squares = vec![(0.0f32, from); w * h];
        for q in self.civs.iter().map(|c| c.pos).filter(|&q| self.exposed(q)) {
            let s = &mut squares[self.bucket(q)];
            *s = (s.0 + 1.0, q);
        }
        squares.into_iter().filter(|s| s.0 > 0.0).map(|(n, q)| (n / (1.0 + from.dist(q) / 200.0), q)).max_by(|a, b| a.0.total_cmp(&b.0)).map(|a| a.1)
    }

    /// Where a driver leaves town: chosen once. The closest edge moves with the driver, so asking for it on
    /// every step meant a new search every 15 m.
    fn way_out(&self, v: &Vehicle) -> P {
        let edge = v.goal.x <= 0.0 || v.goal.y <= 0.0 || v.goal.x >= self.map.w - 0.2 || v.goal.y >= self.map.h - 0.2;
        if edge { v.goal } else { self.off_map(v.pos) }
    }

    fn off_map(&self, from: P) -> P {
        let edges = [p(0.0, from.y), p(self.map.w - 0.1, from.y), p(from.x, 0.0), p(from.x, self.map.h - 0.1)];
        edges.into_iter().min_by(|a, b| a.dist(from).total_cmp(&b.dist(from))).unwrap()
    }

    /// The closest intact safe zone and how far its wall is.
    fn haven(&self, from: P) -> Option<(usize, f32)> {
        (0..self.zones.len())
            .filter(|&i| self.zones[i].closed && !self.zones[i].breached)
            .map(|i| {
                let d = Self::edges(&self.zones[i].poly, true).map(|(a, b)| segment_dist(from, a, b)).fold(f32::MAX, f32::min);
                (i, if point_in(&self.zones[i].poly, from) { 0.0 } else { d })
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    fn middle(&self, zone: usize) -> P {
        let poly = &self.zones[zone].poly;
        let n = poly.len() as f32;
        let mid = p(poly.iter().map(|q| q.x).sum::<f32>() / n, poly.iter().map(|q| q.y).sum::<f32>() / n);
        // The middle of an L or a C lies outside it.
        self.nearest_cell(mid, mid, |c| self.inside[c] as usize == zone + 1 && self.walkable(c)).unwrap_or(mid)
    }

    /// Let riders off on the zone's side of the wall.
    fn unload(&mut self, at: P, zone: usize, count: u32) -> u32 {
        let mid = self.middle(zone);
        let mut left = count;
        for i in 0..count * 4 {
            if left == 0 {
                break;
            }
            // From the vehicle towards the middle until the spot is inside.
            let t = (i % 20) as f32 / 20.0;
            let q = p(at.x + (mid.x - at.x) * t + self.rng.range(-8.0, 8.0), at.y + (mid.y - at.y) * t + self.rng.range(-8.0, 8.0));
            let c = self.cell(q);
            if self.walkable(c) && self.inside[c] as usize == zone + 1 {
                let off = p(self.rng.range(-1.0, 1.0), self.rng.range(-1.0, 1.0));
                self.civs.push(Civ { pos: q, off, dir: p(0.0, 0.0), panic: 0.0, goal: 0 });
                left -= 1;
            }
        }
        count - left
    }

    /// Bus and medivac: load people, drop them somewhere safe, repeat.
    fn transport(&mut self, v: &mut Vehicle) {
        let s = self.stats(v.kind);
        let bus = v.kind == VKind::Bus;
        let pickup = if bus { s.range } else { self.tune.medivac_pickup };
        // Lure: people nearby walk towards the medivac.
        if !bus && v.passengers < s.ammo {
            let mut civs = std::mem::take(&mut self.civs);
            for c in &mut civs {
                let d = c.pos.dist(v.pos);
                if d <= s.range && d > 3.0 && self.exposed(c.pos) {
                    c.panic = 0.0;
                    c.pos = self.advance(c.pos, v.pos, self.tune.civ_panic_speed * DT, |_, b| self.walkable(b));
                }
            }
            self.civs = civs;
        }
        let full = v.passengers >= s.ammo;
        if !full && v.clock < s.rearm {
            let before = v.passengers;
            let mut civs = std::mem::take(&mut self.civs);
            civs.retain(|c| {
                let take = v.passengers < s.ammo && c.pos.dist(v.pos) <= pickup && self.exposed(c.pos);
                v.passengers += take as u32;
                !take
            });
            self.civs = civs;
            if v.passengers > 0 || v.passengers > before {
                v.clock += DT;
            }
        }
        // Full, or loading long enough: deliver.
        let deliver = v.passengers > 0 && (v.passengers >= s.ammo || v.clock >= s.rearm);
        v.think -= DT;
        if deliver {
            let haven = self.haven(v.pos).filter(|_| bus);
            if let Some((z, d)) = haven {
                v.goal = self.middle(z);
                if d <= 20.0 {
                    v.passengers -= self.unload(v.pos, z, v.passengers);
                    if v.passengers == 0 {
                        v.clock = 0.0;
                    }
                }
            } else {
                // No zone left (or a medivac): out of town, where they are saved for good.
                v.goal = if bus { self.way_out(v) } else { self.off_map(v.pos) };
                let stuck = bus && v.path.is_empty() && !v.cut && v.path_to.dist(v.goal) <= 3.0;
                if v.pos.dist(v.goal) < 20.0 || stuck {
                    self.airlifted += v.passengers;
                    (v.passengers, v.clock) = (0, 0.0);
                    if !bus {
                        v.away = self.tune.transport_arrival;
                    }
                }
            }
        } else if v.think <= 0.0 {
            v.think = 2.0;
            // On GUARD too: the nearest exposed group anywhere on the stage.
            match self.crowd(v.pos) {
                Some(q) => v.goal = q,
                // Nobody left to fetch: leave with what it has.
                None if v.passengers > 0 => v.clock = s.rearm,
                None => v.goal = v.post,
            }
        }
    }

    fn shoot(&mut self, v: &mut Vehicle, k: VKind) {
        let s = self.stats(k);
        v.cooldown -= DT;
        if v.ammo == 0 || v.rearm > 0.0 {
            // Shots do not pile up while it loads.
            v.cooldown = v.cooldown.max(DT);
        }
        if v.cooldown > 0.0 {
            return;
        }
        let ship = k == VKind::Battleship;
        let reach = if ship { self.bonus(Ability::RadioTower, v.pos, 0.5, 0.25) } else { 1.0 };
        let haste = self.rallied(v.pos) * if ship { self.bonus(Ability::CommandPost, v.pos, 0.25, 0.125) } else { 1.0 };
        let (min, max) = (if matches!(k, VKind::Tank | VKind::Battleship) { s.min_range } else { 0.0 }, s.range * reach);
        let rate = (s.rate * haste).max(0.01);
        // Shell weapons: aimed at the thickest crowd, no leading; they land where aimed after the flight.
        if s.blast > 0.0 {
            let t = &self.tune;
            let (speed, salvo, scatter) = match k {
                VKind::Gunship => (t.gunship_shell_speed, s.ammo, 25.0),
                VKind::Battleship => (t.ship_shell_speed, 1, 10.0),
                _ => (t.tank_shell_speed, 1, 0.0),
            };
            // The gunship only sees its own circle, the others look around themselves.
            let around = if k == VKind::Gunship { v.post } else { v.pos };
            let Some(aimed) = self.area_target(around, min, max, k == VKind::Tank) else {
                v.cooldown = 0.5;
                return;
            };
            v.aim = Some((aimed.y - v.pos.y).atan2(aimed.x - v.pos.x));
            v.cooldown = 1.0 / rate;
            self.fx.push(Fx::Launch(v.pos));
            for n in 0..salvo {
                let at = p(aimed.x + self.rng.range(-1.0, 1.0) * scatter, aimed.y + self.rng.range(-1.0, 1.0) * scatter);
                // A salvo leaves one missile after another.
                let flight = v.pos.dist(at) / speed.max(1.0) + 0.1 * n as f32;
                // Ultra Hardcore: the gunship no longer spares walls.
                let heavy = k == VKind::Gunship && self.ultra();
                self.blasts.push(Blast { at, radius: s.blast, damage: s.damage, delay: flight, hits_safe_zones: false, heavy, structure: if ship || heavy { s.damage } else { 0.0 }, effect: Effect::Damage, by: By::Vehicle(k), unit: None, from: Some((v.pos, flight)) });
            }
            if k != VKind::Gunship {
                v.ammo -= 1;
            }
            return;
        }
        let needs_sight = k == VKind::Apc;
        let shots = (((DT - v.cooldown) * rate) as u32).max(1).min(v.ammo);
        v.cooldown += shots as f32 / rate;
        for _ in 0..shots {
            let gun = Unit { kind: super::Kind::Turret, pos: v.pos, building: None, level: 0, base: 0, paid: 0, aim: 0.0, ammo: 0, reloads: 0, cooldown: 0.0, fuse: None, dead: false, kills: 0 };
            let Some(t) = self.find_target(&gun, min, max, None, needs_sight) else {
                v.cooldown = 0.25;
                break;
            };
            let z = self.zombies[t];
            v.aim = Some((z.pos.y - v.pos.y).atan2(z.pos.x - v.pos.x));
            v.ammo -= 1;
            // Helicopter guns go through shields.
            let damage = if k == VKind::Helicopter { s.damage } else { self.vs_shield(&z, s.damage) };
            self.zombies[t].damage += damage;
            let hp = self.max_hp(&z);
            self.credit(By::Vehicle(k), (z.damage < hp && z.damage + damage >= hp) as u32);
            self.fx.push(Fx::Shot(v.pos, z.pos));
            if k == VKind::Helicopter && self.ultra() {
                self.kill_friends(z.pos, 3.0);
            }
        }
    }

    /// The ground went from under some drivers (a fallen bridge, rubble): they end up on the closest street.
    pub(super) fn rescue_drivers(&mut self) {
        for i in 0..self.vehicles.len() {
            let v = &self.vehicles[i];
            if v.away > 0.0 || v.kind.flies() || v.kind == VKind::Battleship || self.open_terrain(self.cell(v.pos)) {
                continue;
            }
            if let Some(q) = self.nearest_cell(v.pos, v.pos, |c| self.walkable(c)) {
                let v = &mut self.vehicles[i];
                (v.pos, v.path_to) = (q, p(-1e9, 0.0));
                v.path.clear();
            }
        }
    }

    fn crush(&mut self, k: VKind, at: P, radius: f32) {
        let mut under = Vec::new();
        self.zombies_near(at, radius, |i, _| {
            under.push(i);
            true
        });
        for i in under {
            self.credit(By::Vehicle(k), (self.zombies[i].damage < self.max_hp(&self.zombies[i])) as u32);
            self.zombies[i].damage = f32::MAX;
        }
    }

    pub(super) fn run_vehicles(&mut self) {
        let mut vehicles = std::mem::take(&mut self.vehicles);
        // One new path per step keeps a whole convoy from stalling a frame.
        let mut may_path = true;
        for v in &mut vehicles {
            if v.away > 0.0 {
                v.away -= DT;
                continue;
            }
            let k = v.kind;
            let s = self.stats(k);
            if k.carries() {
                self.transport(v);
            } else {
                if v.rearm > 0.0 {
                    v.rearm -= DT;
                    if v.rearm <= 0.0 {
                        v.ammo = s.ammo;
                        if std::mem::take(&mut v.docked) {
                            v.reloads = APC_RELOADS;
                        }
                    }
                }
                self.shoot(v, k);
                if matches!(k, VKind::Helicopter | VKind::Apc) && v.ammo == 0 && v.reloads > 0 && v.rearm <= 0.0 {
                    v.reloads -= 1;
                    v.rearm = if k == VKind::Apc { APC_RELOAD } else { self.tune.heli_reload.max(DT) };
                }
                // Out of loads: the APC has to drive home.
                let dry = k == VKind::Apc && v.ammo == 0 && v.reloads == 0 && (v.rearm <= 0.0 || v.docked);
                if k == VKind::Battleship {
                    if v.ammo == 0 && v.rearm <= 0.0 {
                        v.rearm = s.rearm / self.bonus(Ability::Supply, v.pos, 0.3, 0.15);
                    }
                    continue;
                }
                v.think -= DT;
                if k == VKind::Gunship {
                    v.clock -= DT;
                }
                if k == VKind::Helicopter && v.ammo == 0 && v.reloads == 0 && v.rearm <= 0.0 || k == VKind::Gunship && v.clock <= 0.0 {
                    // Off the map to rearm, then straight back.
                    let edge = self.off_map(v.pos);
                    // Well past the edge, so the player sees it go.
                    let past = |a: f32, max: f32| if a <= 0.0 { -150.0 } else if a >= max - 0.2 { max + 150.0 } else { a };
                    let exit = p(past(edge.x, self.map.w), past(edge.y, self.map.h));
                    let d = v.pos.dist(exit).max(0.01);
                    let t = (s.speed * DT / d).min(1.0);
                    v.heading = (exit.y - v.pos.y).atan2(exit.x - v.pos.x);
                    v.aim = None;
                    v.pos = p(v.pos.x + (exit.x - v.pos.x) * t, v.pos.y + (exit.y - v.pos.y) * t);
                    if d <= 5.0 {
                        (v.away, v.ammo, v.clock) = (s.rearm, s.ammo, self.tune.gunship_station);
                        v.reloads = self.spare_loads(k);
                        v.think = 0.0;
                    }
                    continue;
                }
                let mut hold = false;
                if dry && self.haven(v.pos).is_none() {
                    // No intact zone left to load at: off the map for good, as far as the streets go.
                    v.goal = self.way_out(v);
                    v.gone = v.pos.dist(v.goal) <= 30.0 || v.path.is_empty() && !v.cut && v.path_to.dist(v.goal) <= 3.0;
                } else if dry {
                    if let Some((z, d)) = self.haven(v.pos) {
                        v.goal = self.middle(z);
                        if d <= 30.0 {
                            hold = true;
                            if v.rearm <= 0.0 {
                                (v.rearm, v.docked) = (s.rearm, true);
                            }
                        }
                    }
                } else if v.think <= 0.0 {
                    v.think = 1.0;
                    // The gunship's circle stays put until the player moves it.
                    v.goal = if k == VKind::Gunship { v.post } else { self.hunting_ground(v) };
                }
                if k == VKind::Tank && v.ammo == 0 && v.rearm <= 0.0 {
                    v.rearm = s.rearm;
                }
                // Gunners stop once their target is well inside range.
                let keep = match k {
                    VKind::Helicopter | VKind::Apc | VKind::Tank if v.stance != Stance::Patrol && !dry && v.goal.dist(v.post) > 1.0 => s.range * 0.6,
                    _ => 0.0,
                };
                // A tank loads where it stands.
                if hold || k == VKind::Tank && v.ammo == 0 || v.pos.dist(v.goal) <= keep {
                    continue;
                }
            }
            if v.away > 0.0 {
                continue;
            }
            // Move: fliers straight (the gunship circles its goal), drivers along the streets.
            let mut to = v.goal;
            if k == VKind::Gunship {
                let a = (v.pos.y - v.goal.y).atan2(v.pos.x - v.goal.x) + 0.3;
                let r = self.tune.gunship_orbit;
                to = p(v.goal.x + r * a.cos(), v.goal.y + r * a.sin());
            } else if !k.flies() {
                if may_path && v.pos.dist(v.goal) > CELL && (v.path_to.dist(v.goal) > 15.0 || v.path.is_empty() && (v.cut || v.path_to.dist(v.goal) > 3.0)) {
                    v.path = self.drive_path(v.pos, v.goal);
                    v.path_to = v.goal;
                    // An empty way is not cut: this is as close as it gets.
                    v.cut = v.path.first().is_some_and(|q| q.dist(v.goal) > 2.0 * CELL);
                    may_path = false;
                }
                // A wall or a fallen bridge may have appeared on the way.
                if v.path.last().is_some_and(|&q| !self.open_terrain(self.cell(q))) {
                    v.path.clear();
                    v.path_to = p(-1e9, 0.0);
                }
                match v.path.last() {
                    Some(&q) => to = q,
                    None => continue,
                }
            }
            let mut step = s.speed * DT;
            while step > 0.0 {
                let d = v.pos.dist(to);
                if d > 0.01 {
                    v.heading = (to.y - v.pos.y).atan2(to.x - v.pos.x);
                    let t = (step / d).min(1.0);
                    v.pos = p(v.pos.x + (to.x - v.pos.x) * t, v.pos.y + (to.y - v.pos.y) * t);
                    if matches!(k, VKind::Tank | VKind::Bulldozer) {
                        self.crush(v.kind, v.pos, self.tune.crush_radius);
                    }
                }
                step -= d.max(0.01);
                if k.flies() || step <= 0.0 {
                    break;
                }
                v.path.pop();
                match v.path.last() {
                    Some(&q) => to = q,
                    None => break,
                }
            }
            v.pos = self.clamp(v.pos);
        }
        vehicles.retain(|v| !v.gone);
        self.vehicles = vehicles;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::tests::test_map;
    use crate::sim::Kind;

    /// Planning done, battle running, zombies standing still so only the vehicle does anything.
    fn field(cards: &[Card], civs: usize) -> Game {
        let mut g = Game::new(test_map(), civs, 3);
        g.tune.die_out_count = 0;
        g.sp = 100;
        for &c in cards {
            g.buy(c).unwrap();
        }
        g.outbreaks.clear();
        g.start();
        g
    }

    fn horde(g: &mut Game, at: P, n: usize) {
        for i in 0..n {
            g.spawn_zombie(p(at.x + (i % 5) as f32, at.y + (i / 5) as f32));
            g.zombies.last_mut().unwrap().stun = 1e9;
        }
    }

    fn run(g: &mut Game, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            g.phase = Phase::Battle;
            g.step();
        }
        g.phase = Phase::Battle;
    }

    /// Stage 4 of Paris is wider than one search.
    #[test]
    fn a_driver_gets_to_the_other_end_of_town() {
        let (map, _) = crate::load_map("paris").unwrap();
        let mut g = Game::new_stage(map.clone(), crate::sim::civ_base(&map), 1, 4);
        let far = |g: &Game, way: f32| g.civs.iter().map(|c| c.pos).max_by(|a, b| (way * (a.x + a.y)).total_cmp(&(way * (b.x + b.y)))).unwrap();
        let (from, to) = (far(&g, -1.0), far(&g, 1.0));
        g.civs.truncate(1);
        g.index_zombies();
        g.vehicles.push(Vehicle::new(VKind::Bulldozer, from, 0));
        g.order_vehicle(0, to);
        for _ in 0..(900.0 / DT) as usize {
            g.run_vehicles();
        }
        let left = g.vehicles[0].pos.dist(to);
        assert!(left < 10.0, "stopped {left:.0} m short of a trip of {:.0} m", from.dist(to));
    }

    /// A long building stands between a dry APC and the east edge.
    #[test]
    fn leaving_town_takes_one_search() {
        let mut g = Game::new(Map::parse("zmap 1\nname T\nsize 600 600\nB 12 560 60 585 60 585 540 560 540\n").unwrap(), 1, 1);
        g.index_zombies();
        g.vehicles.push(Vehicle::new(VKind::Apc, p(500.0, 300.0), 0));
        let (mut ways, mut last) = (0, g.vehicles[0].path_to);
        for _ in 0..(120.0 / DT) as usize {
            g.run_vehicles();
            let Some(v) = g.vehicles.first() else { break };
            ways += (v.path_to != last) as usize;
            last = v.path_to;
        }
        assert!(g.vehicles.is_empty() && ways == 1, "{ways} ways worked out");
    }

    #[test]
    fn shots_do_not_pile_up_while_a_helicopter_loads() {
        let mut g = field(&[Card::Vehicle(VKind::Helicopter)], 1);
        g.time = 20.0;
        horde(&mut g, p(120.0, 400.0), 800);
        g.use_card(Card::Vehicle(VKind::Helicopter), p(125.0, 380.0), p(125.0, 380.0)).unwrap();
        let (mut last, mut most, mut loads) = (g.vehicles[0].ammo, 0, 0);
        for _ in 0..(60.0 / DT) as usize {
            g.zombies.iter_mut().for_each(|z| z.damage = -1e9);
            run(&mut g, DT);
            let ammo = g.vehicles[0].ammo;
            if ammo > last {
                loads += 1;
                last = g.stats(VKind::Helicopter).ammo;
            }
            most = most.max(last - ammo);
            last = ammo;
        }
        assert!(loads > 0 && most <= 5, "{most} rounds in one step after {loads} loads");
    }

    /// The control panel goes down to 0 seconds.
    #[test]
    fn a_reload_time_of_zero_means_at_once() {
        for k in [VKind::Helicopter, VKind::Tank, VKind::Apc] {
            let mut g = field(&[Card::Vehicle(k)], 1);
            g.phase = Phase::Planning;
            g.cash = 10_000;
            g.add_wall(vec![p(60.0, 300.0), p(140.0, 300.0), p(140.0, 380.0), p(60.0, 380.0)], true).unwrap();
            g.phase = Phase::Battle;
            g.time = 20.0;
            (g.tune.heli_reload, g.tune.heli_reloads) = (0.0, 100);
            (g.tune.vehicles[k as usize].rearm, g.tune.vehicles[k as usize].ammo) = (0.0, 2);
            horde(&mut g, p(120.0, 470.0), 50);
            g.use_card(Card::Vehicle(k), p(125.0, 395.0), p(125.0, 395.0)).unwrap();
            let (mut fired, mut last) = (0, g.vehicles[0].ammo);
            for _ in 0..(60.0 / DT) as usize {
                g.zombies.iter_mut().for_each(|z| z.damage = -1e9);
                run(&mut g, DT);
                fired += last.saturating_sub(g.vehicles[0].ammo);
                last = g.vehicles[0].ammo;
            }
            assert!(fired >= 12, "{}: {fired} rounds in a minute", k.name());
        }
    }

    #[test]
    fn levels_cost_more_and_refund_in_full() {
        let mut g = Game::new(test_map(), 100, 1);
        g.sp = 100;
        g.tune.vehicles[VKind::Apc as usize].cost = 10;
        let apc = Card::Vehicle(VKind::Apc);
        for want in [10, 11, 12] {
            assert_eq!(g.card_cost(apc), want);
            g.buy(apc).unwrap();
        }
        assert_eq!((g.sp, g.uses_left(apc)), (67, 3));
        g.buy(Card::Cruise).unwrap();
        assert_eq!(g.uses_left(Card::Cruise), 4);
        g.sell(apc).unwrap();
        assert_eq!(g.sp, 77);
        g.refund_all();
        assert_eq!((g.sp, g.owned().len()), (100, 0));
        g.sp = 0;
        assert!(g.buy(apc).is_err());
    }

    #[test]
    fn a_card_needs_buying_and_runs_out() {
        let mut g = field(&[Card::Paratroopers, Card::Paratroopers], 0);
        let at = p(150.0, 300.0);
        assert!(g.use_card(Card::Airstrike, at, at).is_err());
        assert!(g.buy(Card::Airstrike).is_err(), "no shopping in battle");
        g.use_card(Card::Paratroopers, at, at).unwrap();
        run(&mut g, 15.0);
        assert_eq!(g.officers.len(), 20);
        g.use_card(Card::Paratroopers, at, at).unwrap();
        assert!(g.use_card(Card::Paratroopers, at, at).is_err(), "two levels, two drops");
    }

    #[test]
    fn every_fighting_vehicle_kills() {
        for k in [VKind::Helicopter, VKind::Apc, VKind::Tank, VKind::Gunship, VKind::Bulldozer] {
            let mut g = field(&[Card::Vehicle(k)], 0);
            horde(&mut g, p(180.0, 450.0), 40);
            g.use_card(Card::Vehicle(k), p(60.0, 450.0), p(60.0, 450.0)).unwrap();
            run(&mut g, 20.0);
            assert!(g.kills >= 10, "{}: {} kills", k.name(), g.kills);
            assert_eq!((g.tally[3], g.vehicle_kills[k as usize]), (g.kills, g.kills), "{}", k.name());
        }
    }

    #[test]
    fn the_tank_cannon_has_a_30_m_blind_spot() {
        let mut g = field(&[Card::Vehicle(VKind::Tank)], 0);
        horde(&mut g, p(75.0, 450.0), 5);
        g.use_card(Card::Vehicle(VKind::Tank), p(60.0, 450.0), p(0.0, 0.0)).unwrap();
        g.tune.crush_radius = 0.0;
        run(&mut g, 10.0);
        assert!(g.blasts.is_empty() && g.kills == 0, "too close to shell");
    }

    #[test]
    fn the_gunship_only_fires_into_its_circle() {
        let mut g = field(&[Card::Vehicle(VKind::Gunship)], 0);
        horde(&mut g, p(560.0, 450.0), 10);
        g.use_card(Card::Vehicle(VKind::Gunship), p(60.0, 450.0), p(0.0, 0.0)).unwrap();
        g.cycle_stance(None);
        run(&mut g, 20.0);
        assert_eq!(g.kills, 0, "500 m from the post");
        g.order_vehicle(0, p(400.0, 450.0));
        run(&mut g, 20.0);
        assert!(g.kills > 0);
    }

    #[test]
    fn the_gunship_leaves_after_60_s_for_30_s() {
        let mut g = field(&[Card::Vehicle(VKind::Gunship)], 0);
        horde(&mut g, p(500.0, 100.0), 1);
        g.use_card(Card::Vehicle(VKind::Gunship), p(60.0, 450.0), p(0.0, 0.0)).unwrap();
        run(&mut g, 59.0);
        assert!(g.rearming(VKind::Gunship).is_none());
        run(&mut g, 20.0);
        assert!(g.vehicles[0].away > 0.0 && g.vehicles[0].away <= 30.0);
        run(&mut g, 31.0);
        assert!(g.vehicles[0].away <= 0.0);
    }

    #[test]
    fn an_empty_apc_drives_to_a_zone_and_rearms_in_10_s() {
        let mut g = Game::new(test_map(), 0, 3);
        g.sp = 10;
        g.buy(Card::Vehicle(VKind::Apc)).unwrap();
        g.cash = 100_000;
        g.add_wall(vec![p(20.0, 400.0), p(120.0, 400.0), p(120.0, 500.0), p(20.0, 500.0)], true).unwrap();
        g.add_gate(p(120.0, 450.0)).unwrap();
        g.outbreaks.clear();
        g.start();
        horde(&mut g, p(560.0, 100.0), 1);
        g.use_card(Card::Vehicle(VKind::Apc), p(200.0, 450.0), p(0.0, 0.0)).unwrap();
        (g.vehicles[0].ammo, g.vehicles[0].reloads) = (0, 1);
        run(&mut g, 6.0);
        assert!(g.vehicles[0].ammo > 0 && g.vehicles[0].pos.x > 155.0, "swaps a spare load where it is");
        g.vehicles[0].ammo = 0;
        run(&mut g, 4.0);
        assert!(g.vehicles[0].pos.x < 155.0 && g.vehicles[0].ammo == 0, "back at the wall, still loading");
        run(&mut g, 10.0);
        assert_eq!(g.vehicles[0].ammo, g.tune.vehicles[VKind::Apc as usize].ammo);
        assert_eq!(g.vehicles[0].reloads, 3);
    }

    #[test]
    fn officers_in_gas_neither_walk_nor_shoot() {
        for (row, lasts) in [(Kind::GasMortar as usize, 6.0), (Kind::ChemMine as usize, 8.0), (crate::tuning::GAS_BOMB, 60.0)] {
            let mut g = field(&[Card::Paratroopers], 0);
            assert_eq!(g.tune.weapons[row].lasts, lasts);
            horde(&mut g, p(200.0, 450.0), 5);
            g.pursue = true;
            // Already on the ground: the drop itself is tested with the cards.
            g.officers = (0..20).map(|i| Officer { pos: p(100.0 + i as f32, 450.0), cooldown: 1.0, dead: false, station: 0, medic_used: false }).collect();
            g.hazards.push(Hazard { by: By::Nobody, wild: false, at: p(100.0, 450.0), radius: 60.0, left: lasts, effect: Effect::Gas(lasts) });
            let spots = |g: &Game| g.officers.iter().map(|o| (o.pos.x, o.pos.y)).collect::<Vec<_>>();
            let before = spots(&g);
            run(&mut g, lasts - 0.5);
            assert!(spots(&g) == before && g.zombies.iter().all(|z| z.damage == 0.0));
            run(&mut g, 6.0);
            assert!(spots(&g) != before);
            assert!(g.kills > 0 && g.tally[1] == g.kills);
        }
    }

    #[test]
    fn seek_and_destroy_turns_a_garrison_into_police() {
        let mut g = Game::new(test_map(), 0, 3);
        g.sp = 10;
        g.cash = 10_000;
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        g.buy(Card::SeekDestroy).unwrap();
        g.outbreaks.clear();
        g.start();
        assert!(g.use_card(Card::SeekDestroy, p(400.0, 400.0), p(0.0, 0.0)).is_err());
        g.use_card(Card::SeekDestroy, p(115.0, 115.0), p(0.0, 0.0)).unwrap();
        assert!(g.units[0].dead);
        assert_eq!(g.officers.len(), 10);
        assert!(g.officers.iter().all(|o| g.hunts(o.station) && g.walkable(g.cell(o.pos))));
    }

    #[test]
    fn helicopter_leaves_to_rearm_and_comes_back() {
        let mut g = field(&[Card::Vehicle(VKind::Helicopter)], 0);
        horde(&mut g, p(180.0, 450.0), 5);
        g.use_card(Card::Vehicle(VKind::Helicopter), p(100.0, 450.0), p(0.0, 0.0)).unwrap();
        (g.vehicles[0].ammo, g.vehicles[0].reloads) = (0, 1);
        run(&mut g, 4.0);
        assert!(g.vehicles[0].away <= 0.0 && g.vehicles[0].ammo > 0, "spare load first");
        g.vehicles[0].ammo = 0;
        run(&mut g, 5.0);
        assert!(g.vehicles[0].away > 20.0);
        assert!(g.rearming(VKind::Helicopter).is_some_and(|s| s > 20.0));
        assert!(g.vehicles[0].pos.x < 0.0 || g.vehicles[0].pos.y < 0.0 || g.vehicles[0].pos.x > g.map.w || g.vehicles[0].pos.y > g.map.h);
        run(&mut g, 35.0);
        assert!(g.vehicles[0].away <= 0.0 && g.vehicles[0].ammo > 0);
    }

    #[test]
    fn a_helicopter_in_a_horde_runs_dry_within_40_s() {
        let mut g = field(&[Card::Vehicle(VKind::Helicopter)], 0);
        horde(&mut g, p(180.0, 450.0), 3000);
        g.use_card(Card::Vehicle(VKind::Helicopter), p(100.0, 450.0), p(0.0, 0.0)).unwrap();
        run(&mut g, 40.0);
        assert!(g.rearming(VKind::Helicopter).is_some());
    }

    #[test]
    fn a_nuke_takes_flyers_and_a_dry_apc_with_nowhere_to_load_leaves() {
        let mut g = field(&[Card::Vehicle(VKind::Helicopter), Card::Vehicle(VKind::Apc), Card::Nuke], 0);
        horde(&mut g, p(560.0, 100.0), 1);
        g.tune.card_waits = 1.0;
        let at = p(100.0, 450.0);
        g.time = 100.0;
        g.use_card(Card::Vehicle(VKind::Apc), at, at).unwrap();
        assert_eq!(g.rearming(VKind::Apc), Some(10.0));
        run(&mut g, 11.0);
        (g.vehicles[0].ammo, g.vehicles[0].reloads) = (0, 0);
        run(&mut g, 30.0);
        assert!(g.vehicles.is_empty(), "drove off");
        g.tune.card_waits = 0.0;
        g.use_card(Card::Vehicle(VKind::Helicopter), at, at).unwrap();
        g.use_card(Card::Nuke, at, at).unwrap();
        run(&mut g, 46.0);
        assert!(g.vehicles.is_empty(), "downed");
    }

    #[test]
    fn drivers_cross_the_river_on_the_bridge() {
        let g = field(&[], 0);
        let path = g.drive_path(p(60.0, 100.0), p(500.0, 100.0));
        assert!(path.len() > 100);
        assert!(path.iter().all(|&q| g.walkable(g.cell(q))));
        assert!(path.iter().any(|q| (270.0..330.0).contains(&q.y) && (280.0..320.0).contains(&q.x)));
    }

    #[test]
    fn bus_and_medivac_save_people() {
        for k in [VKind::Bus, VKind::Medivac] {
            let mut g = field(&[Card::Vehicle(k)], 300);
            let at = g.civs[0].pos;
            run(&mut g, 5.0);
            g.use_card(Card::Vehicle(k), at, at).unwrap();
            run(&mut g, 90.0);
            assert!(g.airlifted > 0, "{}: nobody delivered, {} riding", k.name(), g.riding());
            assert_eq!(g.civs.len() + (g.airlifted + g.riding()) as usize, g.initial_civs);
        }
    }

    #[test]
    fn bus_brings_people_inside_an_intact_zone() {
        let mut g = Game::new(test_map(), 300, 3);
        g.sp = 10;
        g.buy(Card::Vehicle(VKind::Bus)).unwrap();
        g.cash = 100_000;
        g.add_wall(vec![p(20.0, 400.0), p(120.0, 400.0), p(120.0, 500.0), p(20.0, 500.0)], true).unwrap();
        g.add_gate(p(120.0, 450.0)).unwrap();
        g.outbreaks.clear();
        g.start();
        run(&mut g, 5.0);
        let inside = |g: &Game| g.civs.iter().filter(|c| g.inside[g.cell(c.pos)] > 0).count();
        let before = inside(&g);
        let at = g.civs.iter().map(|c| c.pos).find(|&q| g.inside[g.cell(q)] == 0).unwrap();
        g.use_card(Card::Vehicle(VKind::Bus), at, at).unwrap();
        run(&mut g, 90.0);
        assert!(inside(&g) > before, "{before} inside before, {} after, {} riding", inside(&g), g.riding());
    }

    #[test]
    fn battleship_floats_fires_and_refunds() {
        let mut g = Game::new(test_map(), 0, 1);
        g.cash = 2000;
        assert!(g.place_ship(p(100.0, 100.0)).is_err(), "not on land");
        g.place_ship(p(300.0, 150.0)).unwrap();
        assert_eq!(g.cash, 1250);
        assert_eq!(g.quote_ship(p(300.0, 450.0)).unwrap().0, 1300);
        g.refund(p(300.0, 150.0)).unwrap();
        assert_eq!((g.cash, g.vehicles.len()), (2000, 0));
        g.place_ship(p(300.0, 150.0)).unwrap();
        g.outbreaks.clear();
        g.start();
        horde(&mut g, p(100.0, 500.0), 30);
        run(&mut g, 15.0);
        assert!(g.kills > 0);
    }

    #[test]
    fn the_whole_hull_must_float() {
        let square = |x: f32, y: f32, w: f32, h: f32| format!("{x} {y} {} {y} {} {} {x} {}", x + w, x + w, y + h, y + h);
        // A 60 m river running north-south, a bridge at y = 450, and a 3 m pier at y = 100..130.
        let text = format!("zmap 1\nsize 600 600\nW {}\nL {}\nG 9 180 450 300 450\n", square(210.0, 0.0, 60.0, 600.0), square(243.0, 99.0, 3.0, 30.0));
        let mut g = Game::new(Map::parse(&text).unwrap(), 0, 1);
        g.cash = 100_000;
        assert!(g.quote_ship(p(240.0, 250.0)).is_ok());
        // Centre afloat, side or end not.
        assert!(g.quote_ship(p(213.0, 250.0)).is_err(), "into the bank");
        assert!(g.quote_ship(p(240.0, 40.0)).is_ok() && g.ship_spot(p(240.0, 40.0)).y > 70.0, "slides back onto the map");
        assert_eq!(g.quote_ship(p(240.0, 400.0)), Err("The hull would hit a bridge"));
        assert!(g.aground(p(240.0, 150.0), std::f32::consts::FRAC_PI_2).0 > 0, "a thin pier between the sides");
        assert!(g.place_ship(p(213.0, 250.0)).is_err() && g.vehicles.is_empty());
    }

    /// Wherever the real Paris lets a ship moor, a fine sweep of its hull finds only water.
    #[test]
    fn berths_on_the_seine_are_all_water() {
        let g = Game::new_stage(Map::parse(include_str!("../maps/paris.map")).unwrap(), 0, 1, 3);
        let mut berths = 0;
        for at in (0..g.terrain.len()).filter(|&c| g.terrain[c] == Terrain::Water).step_by(97).map(|c| g.center(c)) {
            let Ok((_, heading)) = g.quote_ship(at) else { continue };
            let at = g.ship_spot(at);
            berths += 1;
            let (s, c) = heading.sin_cos();
            for i in 0..=300 {
                for j in 0..=36 {
                    let (along, side) = (i as f32 * 0.5 - 75.0, j as f32 * 0.5 - 9.0);
                    let q = p(at.x + c * along - s * side, at.y + s * along + c * side);
                    assert_eq!(g.terrain[g.cell(q)], Terrain::Water, "{at:?} {heading}");
                }
            }
        }
        assert!(berths > 10, "{berths}");
    }

    #[test]
    fn gas_stuns_and_call_to_arms_arms() {
        let mut g = field(&[Card::Gas, Card::CallToArms, Card::Rally], 400);
        let at = g.civs[0].pos;
        g.spawn_zombie(p(at.x + 100.0, at.y));
        g.use_card(Card::Gas, at, at).unwrap();
        run(&mut g, 11.0);
        assert!(g.zombies.iter().all(|z| z.stun > 0.0));
        let civs = g.civs.len();
        g.use_card(Card::CallToArms, g.civs[0].pos, at).unwrap();
        assert_eq!(civs - g.civs.len(), g.officers.len());
        g.use_card(Card::Rally, at, at).unwrap();
        assert_eq!(g.rallied(at), 1.5);
    }

    #[test]
    fn bombs_take_their_figures_from_the_table() {
        let mut g = field(&[Card::Airstrike, Card::Cluster, Card::FireBomb, Card::Nuke, Card::Cure], 1);
        let at = p(100.0, 450.0);
        let mut fired = |c| {
            let n = g.blasts.len();
            g.use_card(c, at, at).unwrap();
            let b = g.blasts[n];
            (g.blasts.len() - n, b.radius, b.delay as u32, b.hits_safe_zones)
        };
        assert_eq!(fired(Card::Airstrike), (6, 140.0, 15, false));
        assert_eq!(fired(Card::Cluster).0, 72);
        assert_eq!(fired(Card::FireBomb).0, 30);
        assert_eq!(fired(Card::Nuke), (1, 1980.0, 45, true));
        assert_eq!(fired(Card::Cure), (1, 20.0, 12, false));
    }

    #[test]
    fn cure_spreads_through_a_chain_of_zombies() {
        let mut g = field(&[Card::Cure], 1);
        for x in [100.0, 118.0, 122.0, 126.0, 140.0] {
            g.spawn_zombie(p(x, 450.0));
        }
        g.zombies.iter_mut().for_each(|z| z.stun = 1e9);
        g.use_card(Card::Cure, p(100.0, 450.0), p(0.0, 0.0)).unwrap();
        run(&mut g, 13.0);
        assert_eq!(g.zombies.len(), 1);
    }
}
