//! Difficulty modes and Free Play mutators (SPEC Parts 1 and 10). Normal with no mutator changes nothing.

use super::*;

pub const LOCKED: &str = "Locked: built on an earlier stage";
/// Seconds until a spent card use comes back (Recharging Arsenal); the spec gives no figure.
const RECHARGE: f32 = 60.0;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Mode {
    #[default]
    Normal,
    Adaptive,
    Hardcore,
    Ultra,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Normal, Mode::Adaptive, Mode::Hardcore, Mode::Ultra];
    pub fn name(self) -> &'static str {
        ["Normal", "Adaptive", "Hardcore", "Ultra Hardcore"][self as usize]
    }
    /// How progress marks a win in this mode.
    pub fn tag(self) -> &'static str {
        ["", "adaptive", "hardcore", "ultra"][self as usize]
    }
    /// Losing or retrying sends the run back to stage 1.
    pub fn wipes(self) -> bool {
        matches!(self, Mode::Hardcore | Mode::Ultra)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mutator {
    FromEdges,
    InsideWalls,
    Landmark,
    NoZones,
    Recharging,
    Swimmers,
    Tough,
}

impl Mutator {
    pub const ALL: [Mutator; 7] = [Mutator::FromEdges, Mutator::InsideWalls, Mutator::Landmark, Mutator::NoZones, Mutator::Recharging, Mutator::Swimmers, Mutator::Tough];
    pub fn name(self) -> &'static str {
        ["From the Edges", "Inside the Walls", "Landmark City", "No Safe Zones", "Recharging Arsenal", "Swimmer Season", "Tough Horde"][self as usize]
    }
    pub fn about(self) -> &'static str {
        [
            "Hordes come in from the stage border.",
            "Roof guns only inside safe zones. Cash +10%.",
            "4 special buildings per km². Cash -35%.",
            "No safe zones. SP +25%.",
            "Spent cards return after 60 s. Units cost +40%.",
            "Three times the swimmers. Cash +15%.",
            "Zombies have 5 to 40 HP. Cash +35%.",
        ][self as usize]
    }
    fn cash(self) -> f32 {
        [1.0, 1.1, 0.65, 1.0, 1.0, 1.15, 1.35][self as usize]
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Rules {
    pub mode: Mode,
    pub mutators: u8,
    /// Adaptive: wins in a row (positive) or losses in a row (negative).
    pub streak: i32,
    /// Bonuses earned by winning, single player only: see `progress::VETERAN`.
    pub veteran: u8,
}

impl Rules {
    pub fn has(&self, m: Mutator) -> bool {
        self.mutators & 1 << m as u8 != 0
    }
    pub fn toggle(&mut self, m: Mutator) {
        self.mutators ^= 1 << m as u8;
    }
    pub fn mutated(&self) -> bool {
        self.mutators != 0
    }
    /// The mark a win is saved under; mutated games are unranked.
    pub fn tag(&self) -> &'static str {
        if self.mutated() { "free" } else { self.mode.tag() }
    }
    /// Share of the usual crowd: a fifth less per loss in a row, down to 20%.
    pub fn crowd(&self) -> f32 {
        let losses = if self.mode == Mode::Adaptive { (-self.streak).clamp(0, 4) } else { 0 };
        (5 - losses) as f32 / 5.0
    }
    /// Horde size: a fifth more per win in a row, up to 200%.
    pub fn horde(&self) -> f32 {
        let wins = if self.mode == Mode::Adaptive { self.streak.clamp(0, 5) } else { 0 };
        (5 + wins) as f32 / 5.0
    }
    pub(super) fn cash(&self) -> f32 {
        let veteran = if self.veteran >= 2 { 1.1 } else { 1.0 };
        veteran * Mutator::ALL.iter().filter(|&&m| self.has(m)).map(|m| m.cash()).product::<f32>()
    }
    pub fn label(&self) -> String {
        let mut names: Vec<&str> = (self.mode != Mode::Normal).then(|| self.mode.name()).into_iter().collect();
        names.extend(Mutator::ALL.iter().filter(|&&m| self.has(m)).map(|m| m.name()));
        names.join(", ")
    }
}

/// How many of each thing came from earlier stages (Ultra Hardcore): the first ones in each list.
#[derive(Clone, Copy, Default)]
pub struct Locks {
    pub zones: usize,
    pub gates: usize,
    pub goals: usize,
    pub units: usize,
    pub vehicles: usize,
}

impl Game {
    pub fn ultra(&self) -> bool {
        self.rules.mode == Mode::Ultra
    }

    /// Hardcore: the city again from stage 1, everything gone.
    pub fn fresh_run(&self) -> Game {
        Game::build(self.map.clone(), self.civ_base, self.seed, 1, self.tune.clone(), self.rules)
    }

    /// Adaptive retry: the plan and its money stay, the crowd follows the streak.
    pub fn adapt(&mut self, streak: i32) {
        self.rules.streak = streak;
        if self.rules.mode != Mode::Adaptive || self.phase != Phase::Planning {
            return;
        }
        let n = (self.reserve.len() as f32 * self.rules.crowd()).round() as usize;
        self.civs = self.reserve[..n].to_vec();
        self.initial_civs = n;
    }

    /// Why READY is refused under the rules.
    pub fn rule_block(&self) -> Option<&'static str> {
        let outside = |u: &Unit| !u.dead && u.kind.on_roof() && self.inside[self.cell(u.pos)] == 0;
        (self.rules.has(Mutator::InsideWalls) && self.units.iter().any(outside)).then_some("A gun is outside the safe zones")
    }

    pub(super) fn refund_unlocked(&mut self) {
        let l = self.locked;
        self.sell_all();
        for u in self.units.split_off(l.units.min(self.units.len())) {
            if u.kind == Kind::Spikes {
                let c = self.cell(u.pos);
                self.spikes[c] = false;
            }
            self.cash += u.paid;
        }
        self.cash += self.vehicles.split_off(l.vehicles.min(self.vehicles.len())).iter().map(|v| v.paid).sum::<i32>();
        self.cash += self.goals.split_off(l.goals.min(self.goals.len())).iter().map(|g| g.paid).sum::<i32>();
        self.cash += self.gates.split_off(l.gates.min(self.gates.len())).iter().map(|g| g.paid).sum::<i32>();
        self.cash += self.zones.split_off(l.zones.min(self.zones.len())).iter().map(|z| z.paid).sum::<i32>();
        self.reprice_zones();
    }

    /// Open cells just inside the stage border that the city's people can be walked to from.
    pub(super) fn edge_spots(&mut self) -> Vec<P> {
        let square = [p(0.0, 0.0), p(self.map.w, 0.0), p(self.map.w, self.map.h), p(0.0, self.map.h)];
        let outline: Vec<P> = self.stage_poly().map_or(square.to_vec(), <[P]>::to_vec);
        let mut field = vec![UNREACHED; self.terrain.len()];
        let Some(from) = self.civs.iter().map(|c| self.cell(c.pos)).find(|&c| self.open_terrain(c)) else { return Vec::new() };
        self.flood(&mut field, std::iter::once(from), UNREACHED - 1, |g, _, b| g.open_terrain(b));
        let mut out = Vec::new();
        for (a, b) in Self::edges(&outline, true) {
            let len = a.dist(b).max(1.0);
            let (nx, ny) = ((a.y - b.y) / len, (b.x - a.x) / len);
            for i in 0..(len / 20.0) as usize {
                let t = (i as f32 + 0.5) * 20.0 / len;
                let on = p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                // Either normal: the outline may run either way round.
                let inward = [8.0, -8.0].map(|d| self.clamp(p(on.x + nx * d, on.y + ny * d))).into_iter().find(|&q| field[self.cell(q)] != UNREACHED && self.play[self.cell(q)]);
                out.extend(inward);
            }
        }
        out
    }

    /// Landmark City: make up the special buildings to 4 per km², biggest footprints first.
    pub(super) fn add_landmarks(&mut self) {
        let map = self.map.clone();
        let want = (self.walkable_land / 1e6 * 4.0).round() as usize;
        let mut big: Vec<usize> = (0..map.buildings.len()).filter(|&i| self.play[self.cell(map.buildings[i].center)]).collect();
        big.sort_by(|&a, &b| map.buildings[b].area.total_cmp(&map.buildings[a].area));
        // Spread out first; close together only if the stage is too small for that.
        for apart in [200.0, 0.0] {
            for &building in &big {
                if self.specials.len() >= want {
                    return;
                }
                let pos = map.buildings[building].center;
                if self.specials.iter().any(|s| s.building == building || s.pos.dist(pos) < apart) {
                    continue;
                }
                let ability = Ability::ALL[self.specials.len() % Ability::ALL.len()];
                let radius = self.special_radius(ability, building);
                let active = ability == Ability::Explosive || ability.roof();
                self.specials.push(Special { building, ability, pos, radius, active, destroyed: false, pursue: true, timer: 0.0 });
            }
        }
    }

    pub(super) fn recharge_step(&mut self) {
        if !self.rules.has(Mutator::Recharging) {
            return;
        }
        for i in 0..self.used.len() {
            if self.used[i] == 0 {
                self.recharging[i] = 0.0;
                continue;
            }
            self.recharging[i] += DT;
            if self.recharging[i] >= RECHARGE {
                (self.used[i], self.recharging[i]) = (self.used[i] - 1, 0.0);
            }
        }
    }

    /// Seconds until a spent use of `card` returns.
    pub fn recharge_in(&self, card: Card) -> Option<f32> {
        let i = card.index();
        (self.rules.has(Mutator::Recharging) && self.used[i] > 0).then(|| RECHARGE - self.recharging[i])
    }

    /// Ultra Hardcore: our own automatic blasts wear down the roofs we hold.
    pub(super) fn wear_held(&mut self, b: &Blast) {
        let held: Vec<usize> = self.units.iter().filter(|u| !u.dead).filter_map(|u| u.building).filter(|&i| !self.fallen(i) && (self.map.buildings[i].center.dist(b.at) <= b.radius || point_in(&self.map.buildings[i].poly, b.at))).collect();
        if held.is_empty() {
            return;
        }
        let mut fell = false;
        for i in held {
            fell |= self.wear(i, b.damage);
        }
        if fell {
            self.update_specials();
        }
    }

    /// Ultra Hardcore: whoever stands within `radius` of `at` dies, walls or not.
    pub(super) fn kill_friends(&mut self, at: P, radius: f32) {
        self.civs.retain(|c| c.pos.dist(at) > radius);
        self.officers.iter_mut().for_each(|o| o.dead |= o.pos.dist(at) <= radius);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::tests::test_map;

    fn rules(mode: Mode, muts: &[Mutator]) -> Rules {
        let mut r = Rules { mode, ..Default::default() };
        muts.iter().for_each(|&m| r.toggle(m));
        r
    }

    fn game(r: Rules) -> Game {
        let mut map = test_map();
        map.stages = vec![vec![p(0.0, 0.0), p(280.0, 0.0), p(280.0, 280.0), p(0.0, 280.0)]];
        Game::ruled(map, 200, 1, 1, r)
    }

    fn square(x: f32, y: f32, s: f32) -> Vec<P> {
        vec![p(x, y), p(x + s, y), p(x + s, y + s), p(x, y + s)]
    }

    #[test]
    fn normal_is_the_plain_game() {
        let (a, b) = (Game::new(test_map(), 200, 1), Game::ruled(test_map(), 200, 1, 1, Rules::default()));
        assert_eq!((a.cash, a.sp, a.initial_civs, a.specials.len(), a.zombie_hp()), (b.cash, b.sp, b.initial_civs, b.specials.len(), b.zombie_hp()));
        assert_eq!((a.cash, a.zombie_hp(), Rules::default().tag()), (starting_cash(200, &Tuning::default()), 1.0, ""));
    }

    #[test]
    fn adaptive_thins_the_crowd_and_grows_the_horde() {
        let at = |streak| game(Rules { mode: Mode::Adaptive, streak, ..Default::default() });
        assert_eq!((at(0).initial_civs, at(-1).initial_civs, at(-9).initial_civs), (200, 160, 40));
        assert!(at(-9).cash < at(0).cash);
        assert_eq!((Rules { mode: Mode::Adaptive, streak: 99, ..Default::default() }.horde(), at(3).initial_civs), (2.0, 200));
        // A retry keeps the money and follows the streak both ways.
        let mut g = at(0);
        let cash = g.cash;
        g.adapt(-2);
        g.apply_tuning();
        assert_eq!((g.initial_civs, g.civs.len(), g.cash), (120, 120, cash));
        g.adapt(1);
        assert_eq!(g.civs.len(), 200);
        let zombies = |streak| {
            let mut g = at(streak);
            g.start();
            g.zombies.len() + g.rising.len()
        };
        assert_eq!(zombies(5), 2 * zombies(0));
    }

    #[test]
    fn hardcore_runs_start_over_at_stage_one() {
        let mut g = game(rules(Mode::Hardcore, &[]));
        g.add_wall(square(60.0, 60.0, 80.0), true).unwrap();
        g.phase = Phase::Won;
        let next = g.next_stage().unwrap();
        assert_eq!((next.stage, next.zones.len(), next.rules), (2, 1, g.rules));
        let again = next.fresh_run();
        assert_eq!((again.stage, again.zones.len(), again.cash, again.rules), (1, 0, game(g.rules).cash, g.rules));
        assert!(Mode::Hardcore.wipes() && Mode::Ultra.wipes() && !Mode::Adaptive.wipes());
    }

    #[test]
    fn ultra_locks_what_was_built_before() {
        let mut g = game(rules(Mode::Ultra, &[]));
        g.cash = 9000;
        g.add_wall(square(60.0, 60.0, 120.0), true).unwrap();
        g.add_gate(p(120.0, 180.0)).unwrap();
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        g.phase = Phase::Won;
        let mut g = g.next_stage().unwrap();
        assert_eq!(g.refund(p(115.0, 115.0)), Err(LOCKED));
        assert_eq!(g.refund(p(120.0, 180.0)), Err(LOCKED));
        assert_eq!(g.refund(p(60.0, 120.0)), Err(LOCKED));
        assert_eq!(g.move_corner(0, 0, p(40.0, 40.0)), Err(LOCKED));
        let cash = g.cash;
        g.add_wall(square(200.0, 200.0, 40.0), true).unwrap();
        g.place(Kind::Spikes, p(240.0, 100.0)).unwrap();
        g.refund_all();
        assert_eq!((g.zones.len(), g.gates.len(), g.units.len(), g.cash), (1, 1, 1, cash));
    }

    #[test]
    fn ultra_guns_kill_friends_even_behind_walls() {
        for (mode, spared) in [(Mode::Normal, true), (Mode::Ultra, false)] {
            let mut g = game(rules(mode, &[]));
            g.add_wall(square(60.0, 60.0, 120.0), true).unwrap();
            let q = p(90.0, 90.0);
            let shell = Blast { at: q, radius: 10.0, damage: 5.0, delay: 0.0, hits_safe_zones: false, heavy: false, structure: 0.0, effect: Effect::Damage, by: By::Nobody, unit: Some(0), from: None };
            assert_eq!(g.blast_kills(&shell, q), !spared);
            assert!(!g.blast_kills(&Blast { unit: None, ..shell }, q), "called strikes still spare the sheltered");
            // The roof we hold wears under our own shells.
            g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
            g.phase = Phase::Battle;
            g.index_zombies();
            g.blasts.push(Blast { at: p(115.0, 115.0), damage: 1e5, ..shell });
            g.explode();
            assert_eq!(g.fallen(0), !spared);
        }
    }

    #[test]
    fn from_the_edges_hordes_start_at_the_border() {
        let mut g = game(rules(Mode::Normal, &[Mutator::FromEdges]));
        g.randomize_outbreaks(3);
        let near = |q: P| Game::edges(g.stage_poly().unwrap(), true).any(|(a, b)| segment_dist(q, a, b) <= 12.0);
        assert!(!g.outbreaks.is_empty() && g.outbreaks.iter().all(|&q| near(q)), "{:?}", g.outbreaks);
    }

    #[test]
    fn inside_the_walls_guns_need_a_zone() {
        let mut g = game(rules(Mode::Normal, &[Mutator::InsideWalls]));
        assert_eq!(g.cash, (starting_cash(200, &Tuning::default()) as f32 * 1.1).round() as i32);
        g.cash = 9000;
        assert!(g.place(Kind::Garrison, p(115.0, 115.0)).is_err());
        g.add_wall(square(60.0, 60.0, 120.0), true).unwrap();
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        g.refund(p(60.0, 120.0)).unwrap();
        g.start();
        assert!(g.rule_block().is_some() && g.phase == Phase::Planning);
    }

    #[test]
    fn landmark_city_adds_specials_and_pays_less() {
        let paris = || Map::parse(include_str!("../maps/paris.map")).unwrap();
        let plain = Game::new_stage(paris(), 10_000, 1, 2);
        let g = Game::ruled(paris(), 10_000, 1, 2, rules(Mode::Normal, &[Mutator::Landmark]));
        let want = (g.walkable_land / 1e6 * 4.0).round() as usize;
        assert!(g.specials.len() == want.max(plain.specials.len()) && want > 0, "{} {want} {}", g.specials.len(), plain.specials.len());
        assert_eq!(g.cash, (starting_cash(g.initial_civs, &g.tune) as f32 * 0.65).round() as i32);
    }

    #[test]
    fn no_safe_zones_gives_more_sp() {
        let mut g = game(rules(Mode::Normal, &[Mutator::NoZones]));
        assert_eq!(g.sp_base, (starting_sp(200) as f32 * 1.25).round() as u32);
        assert!(g.add_wall(square(60.0, 60.0, 80.0), true).is_err() && g.ready_warning().is_none());
        g.add_wall(vec![p(20.0, 20.0), p(60.0, 20.0)], false).unwrap();
    }

    #[test]
    fn recharging_arsenal_returns_cards_and_costs_more() {
        let mut plain = game(Rules::default());
        let mut g = game(rules(Mode::Normal, &[Mutator::Recharging]));
        for g in [&mut plain, &mut g] {
            g.sp = 20;
            g.choose(1, 0, Item::Card(Card::Gas)).unwrap();
            g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
            g.start();
            g.use_card(Card::Gas, p(50.0, 50.0), p(50.0, 50.0)).unwrap();
            for _ in 0..(RECHARGE / DT) as usize + 1 {
                g.recharge_step();
            }
        }
        assert_eq!((plain.uses_left(Card::Gas), g.uses_left(Card::Gas)), (0, 1));
        assert_eq!(g.units[0].paid, (plain.units[0].paid as f32 * 1.4).round() as i32);
    }

    #[test]
    fn swimmer_season_has_three_times_the_swimmers() {
        let share = |r| {
            let mut g = game(r);
            g.tune.swimmer_share = 0.1;
            (g.tune.explosive_share, g.tune.shielded_share) = (0.0, 0.0);
            (0..4000).filter(|_| g.mutation() == Mutant::Swimmer).count() as f32 / 4000.0
        };
        assert!((share(Rules::default()) - 0.1).abs() < 0.02 && (share(rules(Mode::Normal, &[Mutator::Swimmers])) - 0.3).abs() < 0.03);
        assert_eq!(game(rules(Mode::Normal, &[Mutator::Swimmers])).cash, (starting_cash(200, &Tuning::default()) as f32 * 1.15).round() as i32);
    }

    #[test]
    fn tough_horde_runs_from_5_to_40_hp() {
        let mut g = game(rules(Mode::Normal, &[Mutator::Tough]));
        assert_eq!((g.zombie_hp(), g.cash), (5.0, (starting_cash(200, &Tuning::default()) as f32 * 1.35).round() as i32));
        g.time = 1e6;
        assert_eq!(g.zombie_hp(), 40.0);
    }

    #[test]
    fn veterans_get_a_point_and_more_cash() {
        let new = |veteran| Game::ruled(crate::sim::tests::test_map(), 200, 3, 1, Rules { veteran, ..Default::default() });
        let (a, b) = (new(0), new(2));
        assert_eq!(b.sp, a.sp + 1);
        assert!((b.cash - (a.cash as f32 * 1.1) as i32).abs() <= 1);
    }
}
