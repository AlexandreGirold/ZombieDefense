//! Battle cards: bought with skill points while planning, used during the battle.

use super::*;
use std::f32::consts::TAU;

/// Highest level of a card.
pub const MAX_LEVEL: u8 = 9;
const RALLY_RADIUS: f32 = 200.0;
pub const CLUSTER_RADIUS: f32 = 100.0;
pub const CALL_RADIUS: f32 = 150.0;
/// `Officer::station` of an armed civilian.
pub const MILITIA: u16 = u16::MAX;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Card {
    Paratroopers,
    Vehicle(VKind),
    Airstrike,
    Cruise,
    Cluster,
    FireBomb,
    Gas,
    Nuke,
    Cure,
    Rally,
    CallToArms,
}

impl Card {
    /// Shop order: troops and vehicles first.
    pub const ALL: [Card; 17] = [
        Card::Paratroopers,
        Card::Vehicle(VKind::Helicopter),
        Card::Vehicle(VKind::Apc),
        Card::Vehicle(VKind::Tank),
        Card::Vehicle(VKind::Gunship),
        Card::Vehicle(VKind::Bulldozer),
        Card::Vehicle(VKind::Bus),
        Card::Vehicle(VKind::Medivac),
        Card::Airstrike,
        Card::Cruise,
        Card::Cluster,
        Card::FireBomb,
        Card::Gas,
        Card::Nuke,
        Card::Cure,
        Card::Rally,
        Card::CallToArms,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&c| c == self).unwrap()
    }

    pub fn name(self) -> &'static str {
        match self {
            Card::Paratroopers => "Paratroopers",
            Card::Vehicle(k) => k.name(),
            Card::Airstrike => "Airstrike",
            Card::Cruise => "Cruise Missile",
            Card::Cluster => "Cluster Bomb",
            Card::FireBomb => "Fire Bomb",
            Card::Gas => "Gas Bomb",
            Card::Nuke => "Nuke",
            Card::Cure => "The Cure",
            Card::Rally => "Rally",
            Card::CallToArms => "Call to Arms",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Card::Paratroopers => "officers, 5 dmg, 120 m. Shift+Q: guard or pursue",
            Card::Vehicle(VKind::Helicopter) => "flying gun, goes off map to rearm",
            Card::Vehicle(VKind::Apc) => "4 guns, rearms at an intact zone",
            Card::Vehicle(VKind::Tank) => "heavy shells, crushes zombies",
            Card::Vehicle(VKind::Gunship) => "circles and fires missile salvos",
            Card::Vehicle(VKind::Bulldozer) => "runs over the horde",
            Card::Vehicle(VKind::Bus) => "drives 400 people to safety",
            Card::Vehicle(_) => "flies 200 people out",
            Card::Airstrike => "drag: 6 bombs in a line. Spares sheltered",
            Card::Cruise => "precise strikes. Spares sheltered",
            Card::Cluster => "72 small bombs. Spares sheltered",
            Card::FireBomb => "30 fires, burn 40 s. Spares sheltered",
            Card::Gas => "stuns zombies in 350 m for 60 s",
            Card::Nuke => "45 s, 1980 m. KILLS safe zones too",
            Card::Cure => "10 s cloud, turns zombies to ash",
            Card::Rally => "guns in 200 m fire 50% faster for 10 s",
            Card::CallToArms => "arms 5% of people in 150 m",
        }
    }

    /// Row of `Tuning::weapons` for the bombs.
    pub fn row(self) -> Option<usize> {
        match self {
            Card::Airstrike => Some(tuning::AIRSTRIKE),
            Card::Cruise => Some(tuning::CRUISE),
            Card::Cluster => Some(tuning::CLUSTER),
            Card::FireBomb => Some(tuning::FIRE_BOMB),
            Card::Gas => Some(tuning::GAS_BOMB),
            Card::Nuke => Some(tuning::NUKE),
            Card::Cure => Some(tuning::CURE),
            _ => None,
        }
    }

    /// Uses per level.
    fn charges(self) -> u32 {
        match self {
            Card::Cruise => tuning::WEAPONS[tuning::CRUISE].magazine,
            _ => 1,
        }
    }
}

impl Game {
    fn base_cost(&self, card: Card) -> u32 {
        if let Some(row) = card.row() {
            return self.tune.weapons[row].cost;
        }
        match card {
            Card::Paratroopers => 1,
            Card::Vehicle(k) => self.tune.vehicles[k as usize].cost,
            _ => 2,
        }
    }

    pub fn level(&self, card: Card) -> u8 {
        self.loadout[card.index()]
    }

    /// Price of level `n` (1-based): each one 10% dearer than the one before, rounded down.
    fn level_cost(&self, card: Card, n: u8) -> u32 {
        (self.base_cost(card) as f32 * 1.1f32.powi(n as i32 - 1) + 1e-3) as u32
    }

    /// Price of the next level.
    pub fn card_cost(&self, card: Card) -> u32 {
        self.level_cost(card, self.level(card) + 1)
    }

    pub fn uses_left(&self, card: Card) -> u32 {
        // Paratroopers are one drop, bigger with each level.
        let levels = if card == Card::Paratroopers { self.level(card).min(1) } else { self.level(card) };
        (levels as u32 * card.charges()).saturating_sub(self.used[card.index()])
    }

    /// Cards with at least one level, in shop order: these get the number keys.
    pub fn owned(&self) -> Vec<Card> {
        Card::ALL.into_iter().filter(|&c| self.level(c) > 0).collect()
    }

    pub fn buy(&mut self, card: Card) -> Result<(), &'static str> {
        self.planning()?;
        if self.level(card) >= MAX_LEVEL {
            return Err("Highest level");
        }
        let cost = self.card_cost(card);
        if self.sp < cost {
            return Err("Not enough SP");
        }
        self.sp -= cost;
        self.loadout[card.index()] += 1;
        Ok(())
    }

    /// Take back one level while still planning.
    pub fn sell(&mut self, card: Card) -> Result<(), &'static str> {
        self.planning()?;
        let n = self.level(card);
        if n == 0 {
            return Err("Nothing to refund");
        }
        self.sp += self.level_cost(card, n);
        self.loadout[card.index()] -= 1;
        Ok(())
    }

    pub(super) fn sell_all(&mut self) {
        for c in Card::ALL {
            while self.level(c) > 0 && self.sell(c).is_ok() {}
        }
    }

    pub fn use_card(&mut self, card: Card, at: P, to: P) -> Result<(), &'static str> {
        if self.phase != Phase::Battle {
            return Err("Cards are used during battle");
        }
        if self.uses_left(card) == 0 {
            return Err("None left: buy it in the loadout before READY");
        }
        // The table row of a bomb; zeros for the other cards.
        let w = self.tune.weapons[card.row().unwrap_or(tuning::FUEL)];
        let blast = |at, delay| Blast { at, radius: w.radius, damage: w.damage, delay, hits_safe_zones: false, heavy: false, structure: 0.0, effect: Effect::Damage, unit: None, from: None };
        match card {
            Card::Vehicle(k) => self.deploy(k, at)?,
            Card::Paratroopers => {
                if !self.walkable(self.cell(at)) {
                    return Err("Drop them on open ground");
                }
                let want = self.tune.para_officers * self.level(card) as u32;
                let spread = 12.0 * (want as f32 / 20.0).sqrt();
                let mut dropped = 0;
                for _ in 0..want * 10 {
                    if dropped == want {
                        break;
                    }
                    let q = p(at.x + self.rng.range(-spread, spread), at.y + self.rng.range(-spread, spread));
                    if self.walkable(self.cell(q)) {
                        let cooldown = 3.0 + self.rng.f();
                        self.officers.push(Officer { pos: q, cooldown, dead: false, station: 0, medic_used: false });
                        dropped += 1;
                    }
                }
            }
            Card::Airstrike => {
                let (dx, dy) = (to.x - at.x, to.y - at.y);
                let len = (dx * dx + dy * dy).sqrt().max(1.0);
                let (ux, uy) = if len > 5.0 { (dx / len, dy / len) } else { (1.0, 0.0) };
                for i in 0..w.magazine {
                    let d = i as f32 * 35.0;
                    let at = p(at.x + ux * d, at.y + uy * d);
                    self.blasts.push(Blast { heavy: true, structure: w.damage, ..blast(at, w.reload + i as f32 * 0.15) });
                }
            }
            Card::Cruise => self.blasts.push(Blast { heavy: true, structure: w.damage, ..blast(at, w.reload) }),
            Card::Cluster | Card::FireBomb => {
                let effect = if card == Card::FireBomb { Effect::Fire(w.damage, w.lasts) } else { Effect::Damage };
                for _ in 0..w.magazine {
                    let (a, r) = (self.rng.f() * TAU, CLUSTER_RADIUS * self.rng.f().sqrt());
                    let delay = w.reload + self.rng.f();
                    self.blasts.push(Blast { effect, ..blast(p(at.x + r * a.cos(), at.y + r * a.sin()), delay) });
                }
            }
            Card::Gas => self.blasts.push(Blast { effect: Effect::Gas(w.lasts), ..blast(at, w.reload) }),
            Card::Cure => self.blasts.push(Blast { effect: Effect::Cure(w.lasts), ..blast(at, w.reload) }),
            // shortcut: flat 40,000 building damage; SPEC has it falling to 800 at the edge.
            Card::Nuke => self.blasts.push(Blast { hits_safe_zones: true, heavy: true, structure: 40_000.0, ..blast(at, w.reload) }),
            Card::Rally => self.rallies.push((at, 10.0)),
            Card::CallToArms => {
                let near: Vec<usize> = (0..self.civs.len()).filter(|&i| self.civs[i].pos.dist(at) <= CALL_RADIUS).collect();
                if near.is_empty() {
                    return Err("Nobody there to arm");
                }
                let n = (near.len() / 20).max(1);
                // From the back, so the indices still to remove stay put.
                for &i in near.iter().rev().take(n) {
                    let c = self.civs.swap_remove(i);
                    self.officers.push(Officer { pos: c.pos, cooldown: 1.0, dead: false, station: MILITIA, medic_used: false });
                }
            }
        }
        self.used[card.index()] += 1;
        Ok(())
    }

    /// Rallies and roaming paratroopers.
    pub(super) fn run_cards(&mut self) {
        self.rallies.retain_mut(|r| {
            r.1 -= DT;
            r.1 > 0.0
        });
        // A field towards the horde, for paratroopers who go after it.
        if self.pursue && self.tick % 20 == 13 && self.officers.iter().any(|o| o.station == 0) {
            let mut field = std::mem::take(&mut self.to_horde);
            let sources: Vec<usize> = self.zombies.iter().map(|z| self.cell(z.pos)).filter(|&c| self.walkable(c)).collect();
            self.flood(&mut field, sources.into_iter(), UNREACHED - 1, |g, _, b| g.walkable(b));
            self.to_horde = field;
        }
    }

    pub(super) fn rallied(&self, at: P) -> f32 {
        if self.rallies.iter().any(|r| r.0.dist(at) <= RALLY_RADIUS) {
            1.5
        } else {
            1.0
        }
    }
}
