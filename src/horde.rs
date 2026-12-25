//! The zombie player's side of a two-player round: brains, perks, rallies, mutations and powers.
//! Everything hangs off `Game::horde`, which is `None` in single player.

use super::*;
use crate::map::{p, P};

pub const ROUND_SECONDS: f32 = 300.0;
/// The share of the civilians the defender must still have, per stage (the last value serves later ones).
/// The bitten turn at once, so how much a defence keeps differs widely between cities: these are about
/// the middle of what the bot defender of src/balance.rs keeps.
pub fn save_goal(g: &Game) -> f32 {
    let name = g.map.name.to_ascii_lowercase();
    let goals = if name.starts_with("helsinki") {
        [66.0, 31.0, 40.0]
    } else if name.starts_with("kotka") {
        [93.0; 3]
    } else {
        [26.0, 93.0, 98.0]
    };
    goals[(g.stage - 1).min(2)]
}
pub const WARNING: f32 = 3.0;
const EFFECT: f32 = 8.0;
pub const FEWEST_STARTING: u32 = 40;
const HORDES: usize = 3;
const BITES_PER_BRAIN: u32 = 20;
const MAX_BRAINS: u32 = 200;
pub const RALLY_PICK: f32 = 60.0;
const RALLY_COOLDOWN: f32 = 6.0;
const RALLY_TIME: f32 = 30.0;
const MAX_RALLIES: usize = 3;
pub const MUTATE_RADIUS: f32 = 30.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ZPerk {
    ThickHide,
    Gnaw,
    Contagion,
    BigStart,
}

impl ZPerk {
    pub const ALL: [ZPerk; 4] = [ZPerk::ThickHide, ZPerk::Gnaw, ZPerk::Contagion, ZPerk::BigStart];
    pub const MAX: usize = 2;
    pub fn name(self) -> &'static str {
        match self {
            ZPerk::ThickHide => "Thick Hide: +30% health",
            ZPerk::Gnaw => "Gnaw: walls fall 75% faster",
            ZPerk::Contagion => "Contagion: every 4th bite raises two",
            ZPerk::BigStart => "Big Start: hordes 50% larger",
        }
    }
}

/// Turn plain zombies into specials.
pub const MUTATIONS: [(Mutant, &str, u32, usize); 6] = [
    (Mutant::Swimmer, "Swimmers", 20, 8),
    (Mutant::Explosive, "Exploders", 30, 6),
    (Mutant::Shielded, "Shielded", 30, 8),
    (Mutant::Runner, "Runners", 20, 10),
    (Mutant::Screamer, "Screamer", 40, 1),
    (Mutant::Giant, "Giant (eats 10)", 50, 10),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Power {
    Confuse,
    Lure,
    Frenzy,
    Jam,
}

impl Power {
    pub const ALL: [Power; 4] = [Power::Confuse, Power::Lure, Power::Frenzy, Power::Jam];
    pub fn name(self) -> &'static str {
        match self {
            Power::Confuse => "Confusion",
            Power::Lure => "Scream (lure)",
            Power::Frenzy => "Frenzy",
            Power::Jam => "Miasma (jam guns)",
        }
    }
    pub fn cost(self) -> u32 {
        match self {
            Power::Confuse => 50,
            Power::Lure => 60,
            Power::Frenzy => 30,
            Power::Jam => 60,
        }
    }
    pub fn radius(self) -> f32 {
        match self {
            Power::Confuse | Power::Frenzy => 60.0,
            Power::Lure => 80.0,
            Power::Jam => 45.0,
        }
    }
    const COOLDOWN: f32 = 20.0;
}

#[derive(Clone)]
pub struct Rally {
    pub at: P,
    pub ttl: f32,
    pub(super) field: Vec<u32>,
}

/// A power or a mutation on its way: ringed on both screens for `WARNING` seconds first.
#[derive(Clone, Copy)]
pub struct Cast {
    pub at: P,
    /// `None` is a mutation.
    pub power: Option<Power>,
    mutant: usize,
    /// Seconds since it was cast.
    pub age: f32,
}

#[derive(Clone, Default)]
pub struct Horde {
    pub brains: u32,
    pub perks: Vec<ZPerk>,
    /// Where the zombie player wants the hordes to start; the rest stay where chance put them.
    pub spots: Vec<P>,
    pub rallies: [Option<Rally>; MAX_RALLIES],
    pub casts: Vec<Cast>,
    pub rally_wait: f32,
    pub power_wait: [f32; 4],
    screamers: Vec<P>,
    bites: u32,
}

impl Horde {
    pub fn new(perks: Vec<ZPerk>, spots: Vec<P>) -> Horde {
        Horde { brains: 60, perks, spots, ..Default::default() }
    }

    pub fn has(&self, perk: ZPerk) -> bool {
        self.perks.contains(&perk)
    }

    fn active(&self, power: Power, at: P) -> Option<P> {
        self.casts.iter().find(|c| c.power == Some(power) && c.age >= WARNING && c.at.dist(at) <= power.radius()).map(|c| c.at)
    }

    pub fn jammed(&self, at: P) -> bool {
        self.active(Power::Jam, at).is_some()
    }

    pub fn frenzy(&self, at: P) -> f32 {
        if self.active(Power::Frenzy, at).is_some() {
            1.5
        } else {
            1.0
        }
    }

    /// Where a civilian is being drawn to against their will: a lure, a screamer, or for the confused a
    /// direction of their own (six in ten of those caught).
    pub(super) fn pulled(&self, at: P, i: u64) -> Option<P> {
        if let Some(q) = self.active(Power::Lure, at) {
            return Some(q);
        }
        if let Some(&q) = self.screamers.iter().find(|q| q.dist(at) <= 30.0) {
            return Some(q);
        }
        (self.active(Power::Confuse, at).is_some() && nav::noise(i, 91) < 0.6).then(|| {
            let a = nav::noise(i, 92) * std::f32::consts::TAU;
            p(at.x + a.cos() * 20.0, at.y + a.sin() * 20.0)
        })
    }
}

/// A round between two people runs slower than the single-player outbreak, which empties a district in
/// half a minute. Numbers from the bot matches in balance.rs.
pub fn versus_tune(t: &mut crate::tuning::Tuning) {
    // Slow: the bitten turn at once, and faster zombies take a city before the defender can act.
    (t.zombie_speed_min, t.zombie_speed_max) = (1.0, 2.5);
    t.outbreak_size = 6;
}

/// Every two-player city starts with the same number of hordes, whatever its size: with one, a single
/// bomb ended the round in 30 s, and with eight the defender never held.
pub fn versus_hordes(g: &mut Game, seed: u64) {
    let mut spots = g.outbreaks.clone();
    for k in 1..=HORDES as u64 {
        if spots.len() >= HORDES {
            break;
        }
        g.randomize_outbreaks(seed.wrapping_add(k));
        spots.extend_from_slice(&g.outbreaks);
    }
    spots.truncate(HORDES);
    g.outbreaks = spots;
}

impl Game {
    fn horde_mut(&mut self) -> Result<&mut Horde, &'static str> {
        if self.phase != Phase::Battle {
            return Err("Only during the battle");
        }
        self.horde.as_mut().ok_or("No zombie player")
    }

    /// Send the zombies around `from` towards `to`.
    pub fn horde_rally(&mut self, from: P, to: P) -> Result<(), &'static str> {
        if self.horde_mut()?.rally_wait > 0.0 {
            return Err("Rally not ready");
        }
        let dest = self.cell(self.clamp(to));
        if !self.walkable(dest) {
            return Err("Send them to open ground");
        }
        let picked: Vec<usize> = (0..self.zombies.len()).filter(|&i| self.zombies[i].pos.dist(from) <= RALLY_PICK).collect();
        if picked.is_empty() {
            return Err("No zombies there");
        }
        let mut field = vec![UNREACHED; self.terrain.len()];
        self.flood_through_walls(&mut field, std::iter::once(dest), |g, b| g.open_terrain(b));
        let at = self.center(dest);
        let h = self.horde_mut()?;
        h.rally_wait = RALLY_COOLDOWN;
        // A free slot, else the one closest to running out.
        let slot = (0..MAX_RALLIES).min_by(|&a, &b| h.rallies[a].as_ref().map_or(0.0, |r| r.ttl).total_cmp(&h.rallies[b].as_ref().map_or(0.0, |r| r.ttl))).unwrap_or(0);
        h.rallies[slot] = Some(Rally { at, ttl: RALLY_TIME, field });
        for z in &mut self.zombies {
            if z.rally == slot as u8 + 1 {
                z.rally = 0;
            }
        }
        for i in picked {
            self.zombies[i].rally = slot as u8 + 1;
            self.zombies[i].lock = 0.0;
        }
        Ok(())
    }

    fn plain_near(&mut self, at: P, want: usize) -> Vec<usize> {
        let mut near: Vec<(f32, usize)> = self.zombies.iter().enumerate().filter(|(_, z)| z.kind == Mutant::Plain).map(|(i, z)| (z.pos.dist(at), i)).filter(|n| n.0 <= MUTATE_RADIUS).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        near.into_iter().take(want).map(|n| n.1).collect()
    }

    pub fn horde_mutate(&mut self, mutant: usize, at: P) -> Result<(), &'static str> {
        let &(kind, _, cost, count) = MUTATIONS.get(mutant).ok_or("No such mutation")?;
        let brains = self.horde_mut()?.brains;
        if brains < cost {
            return Err("Not enough brains");
        }
        let found = self.plain_near(at, count).len();
        if found == 0 || kind == Mutant::Giant && found < count {
            return Err("Not enough plain zombies there");
        }
        let h = self.horde_mut()?;
        h.brains -= cost;
        h.casts.push(Cast { at, power: None, mutant, age: 0.0 });
        Ok(())
    }

    pub fn horde_power(&mut self, power: Power, at: P) -> Result<(), &'static str> {
        let h = self.horde_mut()?;
        if h.power_wait[power as usize] > 0.0 {
            return Err("Not ready yet");
        }
        if h.brains < power.cost() {
            return Err("Not enough brains");
        }
        h.brains -= power.cost();
        h.power_wait[power as usize] = Power::COOLDOWN;
        h.casts.push(Cast { at, power: Some(power), mutant: 0, age: 0.0 });
        Ok(())
    }

    /// Once per step: the clock runs, casts land and spent rallies free their zombies.
    pub(super) fn run_horde(&mut self) {
        let Some(mut h) = self.horde.take() else { return };
        h.rally_wait = (h.rally_wait - DT).max(0.0);
        h.power_wait.iter_mut().for_each(|w| *w = (*w - DT).max(0.0));
        if self.tick % 20 == 0 {
            h.brains = (h.brains + 1).min(MAX_BRAINS);
        }
        let mut landed = Vec::new();
        for c in &mut h.casts {
            let before = c.age;
            c.age += DT;
            if c.power.is_none() && before < WARNING && c.age >= WARNING {
                landed.push((c.mutant, c.at));
            }
        }
        h.casts.retain(|c| c.age < WARNING + if c.power.is_some() { EFFECT } else { 0.0 });
        for (mutant, at) in landed {
            let (kind, _, _, count) = MUTATIONS[mutant];
            let mut picked = self.plain_near(at, count);
            if kind == Mutant::Giant && picked.len() == count {
                self.zombies[picked[0]].kind = kind;
                picked.remove(0);
                picked.sort_unstable_by(|a, b| b.cmp(a));
                for i in picked {
                    self.zombies.swap_remove(i);
                }
                self.index_zombies();
            } else if kind != Mutant::Giant {
                for i in picked {
                    self.zombies[i].kind = kind;
                }
            }
        }
        for (slot, r) in h.rallies.iter_mut().enumerate() {
            let Some(rally) = r else { continue };
            rally.ttl -= DT;
            let done = rally.ttl <= 0.0;
            let mut left = 0;
            for z in self.zombies.iter_mut().filter(|z| z.rally == slot as u8 + 1) {
                if done || z.pos.dist(rally.at) < 12.0 {
                    z.rally = 0;
                } else {
                    left += 1;
                }
            }
            if done || left == 0 {
                *r = None;
            }
        }
        if self.tick % 10 == 0 {
            h.screamers = self.zombies.iter().filter(|z| z.kind == Mutant::Screamer).map(|z| z.pos).take(10).collect();
        }
        self.horde = Some(h);
    }

    /// Brains for the bitten; returns how many extra zombies rise.
    pub(super) fn horde_bites(&mut self, bitten: usize) -> usize {
        let Some(h) = &mut self.horde else { return 0 };
        let before = h.bites;
        h.bites += bitten as u32;
        h.brains = (h.brains + h.bites / BITES_PER_BRAIN - before / BITES_PER_BRAIN).min(MAX_BRAINS);
        if h.has(ZPerk::Contagion) {
            (h.bites / 4 - before / 4) as usize
        } else {
            0
        }
    }

    /// A round against a zombie player is also lost below the goal and won on the clock.
    pub(super) fn horde_verdict(&mut self) {
        if self.horde.is_none() || self.phase != Phase::Battle {
            return;
        }
        if self.saved_percent() < save_goal(self) {
            self.phase = Phase::Lost;
        } else if self.time >= ROUND_SECONDS {
            self.phase = Phase::Won;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_two_player_city_starts_three_hordes() {
        for name in ["paris", "helsinki", "kotka"] {
            let (map, _) = crate::load_map(name).unwrap();
            let mut g = crate::fresh_game(map, 1, 7);
            versus_hordes(&mut g, 7);
            assert_eq!(g.outbreaks.len(), 3, "{name}");
            let want = match name {
                "helsinki" => 66.0,
                "kotka" => 93.0,
                _ => 26.0,
            };
            assert_eq!(save_goal(&g), want, "{name}");
        }
    }

    fn game() -> Game {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 1);
        g.outbreaks.clear();
        g.civs = vec![Civ { pos: p(450.0, 300.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        g.horde = Some(Horde::new(Vec::new(), Vec::new()));
        g.start();
        for i in 0..12 {
            g.spawn_zombie(p(30.0 + i as f32, 300.0));
        }
        g
    }

    fn run(g: &mut Game, seconds: f32) {
        for _ in 0..(seconds / DT) as usize {
            g.step();
        }
    }

    #[test]
    fn mutations_cost_brains_and_land_after_the_warning() {
        let mut g = game();
        g.zombies.iter_mut().for_each(|z| z.stun = 1e9);
        let at = p(35.0, 300.0);
        g.horde_mutate(0, at).unwrap();
        assert_eq!(g.horde.as_ref().unwrap().brains, 40);
        run(&mut g, 2.0);
        assert!(g.zombies.iter().all(|z| z.kind == Mutant::Plain), "still warning");
        run(&mut g, 1.5);
        assert_eq!(g.zombies.iter().filter(|z| z.kind == Mutant::Swimmer).count(), 8);
        assert_eq!(g.horde_mutate(5, at), Err("Not enough brains"));
        assert!(g.horde_power(Power::Lure, at).is_err());
    }

    #[test]
    fn a_rally_moves_the_horde_where_it_is_told() {
        let mut g = game();
        let to = p(35.0, 420.0);
        g.horde_rally(p(35.0, 300.0), to).unwrap();
        run(&mut g, 5.0);
        let y = g.zombies.iter().map(|z| z.pos.y).sum::<f32>() / g.zombies.len() as f32;
        assert!(y > 340.0, "{y}");
    }

    #[test]
    fn the_clock_and_the_goal_decide_the_round() {
        let mut g = game();
        g.zombies.iter_mut().for_each(|z| z.stun = 1e9);
        g.time = ROUND_SECONDS;
        g.step();
        assert!(g.phase == Phase::Won);
        let mut g = game();
        g.civs.clear();
        g.step();
        assert!(g.phase == Phase::Lost);
    }
}
