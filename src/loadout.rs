//! Battle cards: bought with skill points while planning, used during the battle.

use super::*;
use std::f32::consts::TAU;

/// Slots per row: planning units, battle cards, perks.
pub const ROWS: [usize; 3] = [7, 7, 3];
/// Skill points by starting civilians (sg's benchmark table), straight lines in between.
const SP_TABLE: [(f32, f32); 16] = [(18339.0, 2.0), (19600.0, 3.0), (26842.0, 4.0), (28339.0, 5.0), (41043.0, 8.0), (52981.0, 10.0), (54941.0, 11.0), (61143.0, 12.0), (71861.0, 14.0), (122591.0, 21.0), (161782.0, 26.0), (183154.0, 28.0), (206079.0, 31.0), (215161.0, 32.0), (446346.0, 50.0), (497291.0, 53.0)];

pub fn starting_sp(civs: usize) -> u32 {
    let c = civs as f32;
    if c <= SP_TABLE[0].0 {
        return 2;
    }
    let i = SP_TABLE.iter().position(|r| c <= r.0).unwrap_or(SP_TABLE.len() - 1);
    let ((x0, y0), (x1, y1)) = (SP_TABLE[i - 1], SP_TABLE[i]);
    (y0 + (y1 - y0) * (c - x0) / (x1 - x0)).round() as u32
}

/// Something planning keys can place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deploy {
    Unit(super::Kind),
    Ship,
}

/// A rule for the whole map.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Perk {
    ExtraZones,
    WeakBridges,
    GasBlasts,
    ExplodingOfficers,
    QuickDeploy,
    HotterFire,
    FlammableGas,
    CollapseGas,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Deploy(Deploy),
    Card(Card),
    Perk(Perk),
}

pub type Slots = [[Option<Item>; 7]; 3];

/// The seven units the number keys started with.
pub fn default_slots() -> Slots {
    use super::Kind as K;
    let mut slots: Slots = [[None; 7]; 3];
    for (slot, k) in slots[0].iter_mut().zip([K::Garrison, K::Mortar, K::Sniper, K::Spikes, K::Turret, K::Mine, K::C4]) {
        *slot = Some(Item::Deploy(Deploy::Unit(k)));
    }
    slots
}

/// The chosen slots as saved text: one line a row, names split by commas.
pub fn slots_to_text(slots: &Slots) -> String {
    slots.iter().map(|row| row.map(|i| i.map_or("", Item::name)).join(",") + "\n").collect()
}

/// A missing row stays as a new player has it; a name no longer known leaves its slot empty.
pub fn slots_from_text(s: &str) -> Slots {
    let mut slots = default_slots();
    for (row, line) in s.lines().take(3).enumerate() {
        let all = Item::all(row);
        slots[row] = [None; 7];
        for (i, name) in line.split(',').take(ROWS[row]).enumerate() {
            slots[row][i] = all.iter().copied().find(|a| a.name() == name).filter(|&a| !slots[row].contains(&Some(a)));
        }
    }
    slots
}

impl Item {
    /// Everything that can go in a row.
    pub fn all(row: usize) -> Vec<Item> {
        use super::Kind as K;
        match row {
            0 => [K::Garrison, K::Mortar, K::Sniper, K::Spikes, K::Turret, K::Mine, K::C4, K::Railgun, K::Howitzer, K::Mlrs, K::FireMortar, K::GasMortar, K::ChemMine, K::Napalm, K::Oil]
                .into_iter()
                .map(|k| Item::Deploy(Deploy::Unit(k)))
                .chain([Item::Deploy(Deploy::Ship)])
                .collect(),
            1 => Card::ALL.into_iter().map(Item::Card).collect(),
            _ => [Perk::ExtraZones, Perk::QuickDeploy, Perk::WeakBridges, Perk::HotterFire, Perk::GasBlasts, Perk::ExplodingOfficers, Perk::FlammableGas, Perk::CollapseGas].into_iter().map(Item::Perk).collect(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Item::Deploy(Deploy::Unit(k)) => k.name(),
            Item::Deploy(Deploy::Ship) => "Battleship",
            Item::Card(c) => c.name(),
            Item::Perk(Perk::ExtraZones) => "Extra Safe Zones",
            Item::Perk(Perk::WeakBridges) => "Weak Bridges",
            Item::Perk(Perk::GasBlasts) => "Gas Blasts",
            Item::Perk(Perk::ExplodingOfficers) => "Exploding Officers",
            Item::Perk(Perk::QuickDeploy) => "Quick Deploy",
            Item::Perk(Perk::HotterFire) => "Hotter Fire",
            Item::Perk(Perk::FlammableGas) => "Flammable Gas",
            Item::Perk(Perk::CollapseGas) => "Collapse Gas",
        }
    }

    pub fn about(self) -> &'static str {
        use super::Kind as K;
        match self {
            Item::Deploy(Deploy::Unit(k)) => match k {
                K::Garrison => "Rooftop squad firing fast at the nearest zombie. Bigger roofs reach further.",
                K::Mortar => "Lobs blasts into the thickest crowd in range.",
                K::Sniper => "Long, narrow cone of fire. You choose where it points.",
                K::Spikes => "Cheap street strip that slows zombies.",
                K::Turret => "Very fast, short range, one magazine.",
                K::Mine => "Goes off shortly after a zombie steps near.",
                K::C4 => "Huge charge you set off yourself. Breaks bridges and walls.",
                K::Railgun => "Bolt that pierces a whole line. You aim it.",
                K::Howitzer => "Very long range shells with a wide blast.",
                K::Mlrs => "Volleys of rockets, then a long reload.",
                K::FireMortar => "Sets the ground on fire.",
                K::GasMortar => "Gas cloud that stuns whoever is in it.",
                K::ChemMine => "Mine that stuns instead of killing.",
                K::Napalm => "Drum you set alight yourself.",
                K::Oil => "Slick that burns when fire reaches it.",
            },
            Item::Deploy(Deploy::Ship) => "Moored on open water, shells from far away.",
            Item::Card(c) => c.about(),
            Item::Perk(Perk::ExtraZones) => "Draw 3 more safe zones.",
            Item::Perk(Perk::WeakBridges) => "Bridges start the battle at 28% health.",
            Item::Perk(Perk::GasBlasts) => "Explosions leave a short stun gas. Not the nuke.",
            Item::Perk(Perk::ExplodingOfficers) => "Bitten officers blow up zombies instead of turning.",
            Item::Perk(Perk::QuickDeploy) => "Cards are ready a third sooner.",
            Item::Perk(Perk::HotterFire) => "Fires burn wider and hurt half as much again.",
            Item::Perk(Perk::FlammableGas) => "Fire sets stun gas alight.",
            Item::Perk(Perk::CollapseGas) => "Falling bridges and buildings leave stun gas.",
        }
    }
}

/// Highest level of a card.
pub const MAX_LEVEL: u8 = 9;
const RALLY_RADIUS: f32 = 200.0;
pub const CLUSTER_RADIUS: f32 = 100.0;
pub const CALL_RADIUS: f32 = 150.0;
/// Seconds from the order until the plane is over the start of the line.
pub const PARA_ARRIVAL: f32 = 8.0;
const PLANE_SPEED: f32 = 80.0;
/// Seconds under the parachute.
const FALL: f32 = 4.0;

/// A plane on its way to drop officers along a line.
#[derive(Clone)]
pub struct Drop {
    from: P,
    /// Unit vector along the line.
    pub dir: P,
    age: f32,
    arrive: f32,
    /// How far back the plane starts, off the map.
    entry: f32,
    /// Where each officer lands and when, soonest first.
    spots: Vec<(P, f32)>,
    landed: usize,
}

impl Drop {
    pub fn plane(&self) -> P {
        let d = if self.age < self.arrive { -self.entry * (1.0 - self.age / self.arrive) } else { (self.age - self.arrive) * PLANE_SPEED };
        p(self.from.x + self.dir.x * d, self.from.y + self.dir.y * d)
    }

    /// Officers still in the air: where they land, and how far they have left to fall (1 to 0).
    pub fn chutes(&self) -> impl Iterator<Item = (P, f32)> + '_ {
        self.spots[self.landed..].iter().map(|&(at, land)| (at, (land - self.age) / FALL)).filter(|c| c.1 <= 1.0)
    }
}

/// `Officer::station` of an armed civilian.
pub const MILITIA: u16 = u16::MAX;
/// `Officer::station` of a garrison crew sent out by Seek & Destroy.
pub const SEEK: u16 = u16::MAX - 1;
/// Officers that come out, by the garrison's level.
const SEEK_OFFICERS: [u32; 4] = [10, 30, 60, 120];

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
    SeekDestroy,
    Demolition,
}

impl Card {
    /// Shop order: troops and vehicles first.
    pub const ALL: [Card; 19] = [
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
        Card::SeekDestroy,
        Card::Demolition,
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
            Card::SeekDestroy => "Seek & Destroy",
            Card::Demolition => "Controlled Demolition",
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Card::Paratroopers => "20 officers a drop, 5 dmg, 120 m. Shift+{stance}: guard or pursue",
            Card::Vehicle(VKind::Helicopter) => "flying gun, goes off map to rearm",
            Card::Vehicle(VKind::Apc) => "4 guns, rearms at an intact zone",
            Card::Vehicle(VKind::Tank) => "heavy shells, crushes zombies",
            Card::Vehicle(VKind::Gunship) => "circles and fires missile salvos",
            Card::Vehicle(VKind::Bulldozer) => "runs over the horde",
            Card::Vehicle(VKind::Bus) => "drives 400 people to safety",
            Card::Vehicle(_) => "flies 200 people out",
            Card::Airstrike => "drag: 6 bombs in a line. Breaks walls, roofs",
            Card::Cruise => "precise strikes. Breaks walls, roofs",
            Card::Cluster => "72 small bombs. Spares sheltered",
            Card::FireBomb => "30 fires, burn 40 s. Spares sheltered",
            Card::Gas => "stuns zombies in 350 m for 60 s",
            Card::Nuke => "45 s, 1980 m. KILLS safe zones too",
            Card::Cure => "10 s cloud, turns zombies to ash",
            Card::Rally => "guns in 200 m fire 50% faster for 10 s",
            Card::CallToArms => "arms 5% of people in 150 m",
            Card::SeekDestroy => "a garrison leaves its roof to hunt",
            Card::Demolition => "drag: topple a 60 m tower. 3 uses, from 0:20",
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

    /// Seconds of battle before the card can be called, then seconds for a vehicle to arrive.
    /// From the reference game's fan wikis and the owner's table. Bombs keep their arrival in the weapons
    /// table, paratroopers in `PARA_ARRIVAL`, the two transports in the tuning panel.
    fn wait(self) -> (f32, f32) {
        match self {
            Card::Paratroopers => (0.0, 0.0),
            Card::Vehicle(VKind::Apc) => (15.0, 10.0),
            Card::Vehicle(VKind::Bulldozer) => (20.0, 10.0),
            Card::Vehicle(VKind::Helicopter | VKind::Tank) => (30.0, 10.0),
            Card::Vehicle(VKind::Gunship) => (45.0, 8.0),
            Card::Vehicle(_) => (0.0, 0.0),
            Card::SeekDestroy => (10.0, 0.0),
            Card::CallToArms => (15.0, 0.0),
            Card::Rally | Card::Demolition => (20.0, 0.0),
            Card::FireBomb | Card::Gas | Card::Cruise => (30.0, 0.0),
            Card::Airstrike | Card::Cluster | Card::Cure => (45.0, 0.0),
            Card::Nuke => (90.0, 0.0),
        }
    }

    /// Uses per level.
    fn charges(self) -> u32 {
        match self {
            Card::Cruise => tuning::WEAPONS[tuning::CRUISE].magazine,
            Card::Demolition => 3,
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
            Card::Demolition => 1,
            _ => 2,
        }
    }

    pub fn level(&self, card: Card) -> u8 {
        self.loadout[card.index()]
    }

    /// Price of level `n` (1-based): the previous level's price x 1.10, rounded down.
    fn level_cost(&self, card: Card, n: u8) -> u32 {
        (1..n).fold(self.base_cost(card), |cost, _| cost * 11 / 10)
    }

    /// Price of the next level.
    pub fn card_cost(&self, card: Card) -> u32 {
        self.level_cost(card, self.level(card) + 1)
    }

    pub fn uses_left(&self, card: Card) -> u32 {
        (self.level(card) as u32 * card.charges()).saturating_sub(self.used[card.index()])
    }

    /// Bought cards with the slot (number key) they sit in.
    pub fn owned(&self) -> Vec<(usize, Card)> {
        (0..ROWS[1])
            .filter_map(|i| match self.equipped[1][i] {
                Some(Item::Card(c)) if self.level(c) > 0 => Some((i, c)),
                _ => None,
            })
            .collect()
    }

    /// Seconds until `card` may be called.
    pub fn lock_left(&self, card: Card) -> f32 {
        let lock = match card {
            Card::Vehicle(k) if k.carries() => self.tune.transport_ready,
            c => c.wait().0 * self.tune.card_waits,
        };
        (lock * self.quick() - self.time).max(0.0)
    }

    /// Seconds a fighting vehicle takes to arrive once called.
    pub(super) fn arrival(&self, kind: VKind) -> f32 {
        Card::Vehicle(kind).wait().1 * self.tune.card_waits
    }

    /// How much of a card's waiting time is left with Quick Deploy.
    pub fn quick(&self) -> f32 {
        if self.has(Perk::QuickDeploy) { 0.67 } else { 1.0 }
    }

    pub fn has(&self, perk: Perk) -> bool {
        self.equipped[2].contains(&Some(Item::Perk(perk)))
    }

    /// Put `item` in a slot, replacing what was there. A card is bought at level 1 if affordable.
    pub fn choose(&mut self, row: usize, i: usize, item: Item) -> Result<(), &'static str> {
        self.planning()?;
        if !Item::all(row).contains(&item) || self.equipped[row].contains(&Some(item)) || i >= ROWS[row] {
            return Err("Already chosen");
        }
        self.clear_slot(row, i)?;
        self.equipped[row][i] = Some(item);
        match item {
            Item::Card(c) => self.buy(c),
            _ => Ok(()),
        }
    }

    fn clear_slot(&mut self, row: usize, i: usize) -> Result<(), &'static str> {
        match self.equipped[row][i] {
            Some(Item::Card(c)) => while self.level(c) > 0 {
                self.sell(c)?;
            },
            Some(Item::Perk(Perk::ExtraZones)) if self.zone_count() > self.max_zones() - 3 => return Err("Remove the extra safe zones first"),
            _ => {}
        }
        self.equipped[row][i] = None;
        Ok(())
    }

    /// Right click: one card level less, or take the thing out of its slot.
    pub fn unequip(&mut self, row: usize, i: usize) -> Result<(), &'static str> {
        self.planning()?;
        match self.equipped[row][i] {
            Some(Item::Card(c)) if self.level(c) > 0 => self.sell(c),
            _ => self.clear_slot(row, i),
        }
    }

    pub fn swap_slots(&mut self, row: usize, a: usize, b: usize) {
        if self.phase == Phase::Planning {
            self.equipped[row].swap(a, b);
        }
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
        if self.lock_left(card) > 0.0 {
            return Err("Not ready yet");
        }
        // The table row of a bomb; zeros for the other cards.
        let w = self.tune.weapons[card.row().unwrap_or(tuning::FUEL)];
        let blast = |at, delay| Blast { at, radius: w.radius, damage: w.damage, delay, hits_safe_zones: false, heavy: false, structure: 0.0, effect: Effect::Damage, unit: None, from: None };
        match card {
            Card::Vehicle(k) => self.deploy(k, at)?,
            Card::Paratroopers => self.call_drop(at, to)?,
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
                    // Cluster bombs hurt bridges, not walls or buildings.
                    let structure = if card == Card::Cluster { w.damage } else { 0.0 };
                    self.blasts.push(Blast { effect, structure, ..blast(p(at.x + r * a.cos(), at.y + r * a.sin()), delay) });
                }
            }
            Card::Gas => self.blasts.push(Blast { effect: Effect::Gas(w.lasts), ..blast(at, w.reload) }),
            Card::Cure => self.blasts.push(Blast { effect: Effect::Cure(w.lasts), ..blast(at, w.reload) }),
            // shortcut: flat 40,000 building damage; SPEC has it falling to 800 at the edge.
            Card::Nuke => self.blasts.push(Blast { hits_safe_zones: true, heavy: true, structure: 40_000.0, ..blast(at, w.reload) }),
            Card::Rally => self.rallies.push((at, 10.0)),
            Card::SeekDestroy => self.seek_and_destroy(at)?,
            Card::Demolition => self.demolish(at, to)?,
            Card::CallToArms => {
                if self.arm_civilians(at, CALL_RADIUS, 0.05) == 0 {
                    return Err("Nobody there to arm");
                }
            }
        }
        self.used[card.index()] += 1;
        Ok(())
    }

    /// Send a plane along `from` to `to`; a plain click gives a short line.
    fn call_drop(&mut self, from: P, to: P) -> Result<(), &'static str> {
        let (from, to) = if from.dist(to) < 5.0 { (p(from.x - 30.0, from.y), p(from.x + 30.0, from.y)) } else { (from, to) };
        let len = from.dist(to);
        let dir = p((to.x - from.x) / len, (to.y - from.y) / len);
        let arrive = PARA_ARRIVAL;
        let want = self.tune.para_officers;
        let mut spots = Vec::new();
        for i in 0..want {
            let along = len * (i as f32 + 0.5) / want as f32;
            let q = p(from.x + dir.x * along + self.rng.range(-6.0, 6.0), from.y + dir.y * along + self.rng.range(-6.0, 6.0));
            // Never on water, a roof or outside the stage: the closest open ground instead.
            let q = self.onto_ground(self.clamp(q));
            let ground = (0..40)
                .flat_map(|r| (0..16).map(move |a| (r as f32 * CELL, a as f32 * TAU / 16.0)))
                .map(|(r, a)| self.clamp(p(q.x + r * a.cos(), q.y + r * a.sin())))
                .find(|&g| self.walkable(self.cell(g)) && self.play[self.cell(g)]);
            if let Some(g) = ground {
                spots.push((g, arrive + along / PLANE_SPEED + FALL));
            }
        }
        if spots.is_empty() {
            return Err("Drop them on open ground");
        }
        // Back along the line until clear of the map.
        let mut entry = 150.0;
        while self.on_map(p(from.x - dir.x * (entry - 150.0), from.y - dir.y * (entry - 150.0))) {
            entry += 50.0;
        }
        self.drops.push(Drop { from, dir, age: 0.0, arrive, entry, spots, landed: 0 });
        Ok(())
    }

    fn on_map(&self, q: P) -> bool {
        q.x >= 0.0 && q.y >= 0.0 && q.x < self.map.w && q.y < self.map.h
    }

    /// A shot from under a canopy, at the zombie closest to where this one will land, so the spot gets cleared.
    /// From above there is nothing in the way, and nothing can bite back.
    fn shoot_from_the_air(&mut self, land: P) {
        let mut best = None;
        let mut best_d = f32::MAX;
        self.zombies_near(land, self.tune.para_range, |i, d| {
            if d < best_d && self.zombies[i].damage < self.max_hp(&self.zombies[i]) {
                (best, best_d) = (Some(i), d);
            }
            true
        });
        if let Some(i) = best {
            let z = self.zombies[i];
            self.zombies[i].damage += self.vs_shield(&z, self.tune.para_damage);
            self.tally[1] += (self.zombies[i].damage >= self.max_hp(&z)) as u32;
            self.fx.push(Fx::Shot(land, z.pos));
        }
    }

    fn run_drops(&mut self) {
        let mut drops = std::mem::take(&mut self.drops);
        for d in &mut drops {
            d.age += DT;
            // As often as officers on the ground.
            if self.tick % ((self.tune.officer_reload / DT).round() as u64).max(1) == 0 {
                for (land, _) in d.chutes() {
                    self.shoot_from_the_air(land);
                }
            }
            while d.spots.get(d.landed).is_some_and(|s| s.1 <= d.age) {
                // Already aiming: they fire as soon as their feet are down.
                let cooldown = 0.5 * self.rng.f();
                self.officers.push(Officer { pos: d.spots[d.landed].0, cooldown, dead: false, station: 0, medic_used: false });
                d.landed += 1;
            }
        }
        drops.retain(|d| {
            let q = d.plane();
            let gone = d.age > d.arrive && !self.on_map(p(q.x - d.dir.x * 150.0, q.y - d.dir.y * 150.0));
            d.landed < d.spots.len() || !gone
        });
        self.drops = drops;
    }

    /// The crew of the garrison at `at` takes to the streets for good.
    fn seek_and_destroy(&mut self, at: P) -> Result<(), &'static str> {
        let building = self.building_under(at);
        let i = (self.units.iter())
            .position(|u| u.kind == super::Kind::Garrison && !u.dead && (building.is_some() && u.building == building || u.pos.dist(at) <= 15.0))
            .ok_or("Click a garrison")?;
        let (from, want) = (self.units[i].pos, SEEK_OFFICERS[self.units[i].level]);
        // The closest open ground: the building itself is not walkable.
        let door = (0..60)
            .flat_map(|r| (0..16).map(move |a| (r as f32 * CELL, a as f32 * TAU / 16.0)))
            .map(|(r, a)| self.clamp(p(from.x + r * a.cos(), from.y + r * a.sin())))
            .find(|&q| self.walkable(self.cell(q)))
            .ok_or("No way out of that building")?;
        for _ in 0..want {
            let q = p(door.x + self.rng.range(-8.0, 8.0), door.y + self.rng.range(-8.0, 8.0));
            let pos = if self.walkable(self.cell(q)) { q } else { door };
            let cooldown = 0.5 + self.rng.f();
            self.officers.push(Officer { pos, cooldown, dead: false, station: SEEK, medic_used: false });
        }
        self.units[i].dead = true;
        Ok(())
    }

    /// Rallies and roaming paratroopers.
    pub(super) fn run_cards(&mut self) {
        self.run_drops();
        self.rallies.retain_mut(|r| {
            r.1 -= DT;
            r.1 > 0.0
        });
        // A field towards the horde, for officers who go after it.
        if self.tick % 20 == 13 && self.officers.iter().any(|o| self.hunts(o.station)) {
            let mut field = std::mem::take(&mut self.to_horde);
            field.resize(self.gw * self.gh, UNREACHED); // empty until first needed
            let sources: Vec<usize> = self.zombies.iter().map(|z| self.cell(z.pos)).filter(|&c| self.officer_open(c)).collect();
            self.flood(&mut field, sources.into_iter(), UNREACHED - 1, |g, _, b| g.officer_open(b));
            self.to_horde = field;
        }
        // And one back into the zones, for police told to guard again while outside.
        let stray = |o: &Officer| o.station > 0 && o.station < MILITIA && !self.hunts(o.station) && self.inside[self.cell(o.pos)] == 0;
        if self.tick % 20 == 3 && self.officers.iter().any(stray) {
            let mut field = std::mem::take(&mut self.to_home);
            field.resize(self.gw * self.gh, UNREACHED);
            let sources: Vec<usize> = (0..self.inside.len()).filter(|&c| self.inside[c] > 0 && self.walkable(c)).collect();
            self.flood(&mut field, sources.into_iter(), UNREACHED - 1, |g, _, b| g.officer_open(b));
            self.to_home = field;
        }
    }

    /// Do officers of this station go after the horde? 0 is paratroopers, others police stations.
    pub(super) fn hunts(&self, station: u16) -> bool {
        match station {
            0 => self.pursue,
            MILITIA | SEEK => true,
            n => self.specials[n as usize - 1].pursue,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::tests::test_map;

    #[test]
    fn skill_points_follow_the_table() {
        for (civs, sp) in SP_TABLE {
            assert_eq!(starting_sp(civs as usize), sp as u32, "{civs}");
        }
        for civs in [0, 2626, 6188, 8142, 18500] {
            assert_eq!(starting_sp(civs), 2, "{civs}");
        }
        assert_eq!((Game::new(test_map(), 300, 1).sp, starting_sp(52981)), (2, 10));
    }

    #[test]
    fn choosing_swapping_and_unequipping() {
        let mut g = Game::new(test_map(), 100, 1);
        g.sp = 10;
        let (apc, tank) = (Item::Card(Card::Vehicle(VKind::Apc)), Item::Card(Card::Vehicle(VKind::Tank)));
        g.choose(1, 0, apc).unwrap();
        assert!(g.choose(1, 1, apc).is_err(), "one slot each");
        assert!(g.choose(1, 1, Item::Perk(Perk::GasBlasts)).is_err(), "wrong row");
        g.swap_slots(1, 0, 3);
        assert_eq!(g.owned(), [(3, Card::Vehicle(VKind::Apc))]);
        g.choose(1, 3, tank).unwrap();
        assert_eq!(g.sp, 8, "replacing refunds");
        g.unequip(1, 3).unwrap();
        assert_eq!((g.sp, g.equipped[1][3]), (10, Some(tank)), "first one level less");
        g.unequip(1, 3).unwrap();
        assert_eq!(g.equipped[1][3], None);
        let zones = g.max_zones();
        g.choose(2, 0, Item::Perk(Perk::ExtraZones)).unwrap();
        assert_eq!(g.max_zones(), zones + 3);
    }

    fn with(perk: Perk) -> Game {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 3);
        g.tune.die_out_count = 0;
        g.choose(2, 0, Item::Perk(perk)).unwrap();
        g.outbreaks.clear();
        g
    }

    fn blast(effect: Effect) -> Blast {
        Blast { at: p(100.0, 450.0), radius: 20.0, damage: 0.0, delay: 0.0, hits_safe_zones: false, heavy: false, structure: 0.0, effect, unit: None, from: None }
    }

    fn step(g: &mut Game, ticks: usize) {
        for _ in 0..ticks {
            g.phase = Phase::Battle;
            g.step();
        }
    }

    #[test]
    fn weak_bridges_start_damaged() {
        let mut g = with(Perk::WeakBridges);
        g.start();
        assert!(g.bridges.iter().all(|b| b.hp <= b.max_hp * 0.28));
    }

    #[test]
    fn gas_blasts_leave_gas() {
        let mut g = with(Perk::GasBlasts);
        g.start();
        g.blasts.push(blast(Effect::Damage));
        step(&mut g, 1);
        assert!(g.gassed(p(100.0, 450.0)));
    }

    #[test]
    fn a_bitten_officer_explodes() {
        let mut g = with(Perk::ExplodingOfficers);
        g.start();
        g.sp = 10;
        for x in [100.0, 101.0, 106.0] {
            g.spawn_zombie(p(x, 450.0));
        }
        g.zombies.iter_mut().for_each(|z| z.stun = 1e9);
        g.zombies[0].stun = 0.0;
        g.tune.para_damage = 0.0;
        g.officers.push(super::super::Officer { pos: p(100.0, 450.0), cooldown: 9.0, dead: false, station: 0, medic_used: false });
        step(&mut g, 20);
        assert!(g.officers.is_empty() && g.zombies.len() < 3);
    }

    #[test]
    fn quick_deploy_shortens_the_wait() {
        let mut g = with(Perk::QuickDeploy);
        g.sp = 10;
        g.buy(Card::Airstrike).unwrap();
        g.tune.card_waits = 1.0;
        g.start();
        let at = p(100.0, 450.0);
        g.time = 45.0 * 0.67 - 1.0;
        assert!(g.use_card(Card::Airstrike, at, at).is_err());
        g.time += 2.0;
        g.use_card(Card::Airstrike, at, at).unwrap();
        // The bombs take as long as ever.
        assert!((g.blasts[0].delay - 15.0).abs() < 0.01);
    }

    #[test]
    fn hotter_fire_is_wider_and_stronger() {
        let mut g = with(Perk::HotterFire);
        g.start();
        g.blasts.push(blast(Effect::Fire(10.0, 5.0)));
        step(&mut g, 1);
        assert!(matches!(g.hazards[0].effect, Effect::Fire(d, _) if d == 15.0));
        assert_eq!(g.hazards[0].radius, 25.0);
    }

    #[test]
    fn flammable_gas_catches_fire() {
        let mut g = with(Perk::FlammableGas);
        g.start();
        g.blasts.push(blast(Effect::Gas(30.0)));
        g.blasts.push(blast(Effect::Fire(10.0, 1.0)));
        step(&mut g, 20);
        assert!(!g.gassed(p(100.0, 450.0)));
        assert!(g.hazards.iter().any(|h| matches!(h.effect, Effect::Fire(..)) && h.left > 1.0));
    }

    #[test]
    fn a_fallen_bridge_leaves_gas() {
        let mut g = with(Perk::CollapseGas);
        g.start();
        g.collapse(0);
        assert_eq!(g.hazards.len(), 1);
    }

    #[test]
    fn chosen_slots_survive_saving() {
        let mut slots = default_slots();
        slots[0].swap(0, 6);
        slots[0][1] = None;
        slots[1][2] = Some(Item::Card(Card::Vehicle(VKind::Tank)));
        slots[2][1] = Some(Item::Perk(Perk::GasBlasts));
        assert_eq!(slots_from_text(&slots_to_text(&slots)), slots);
        assert_eq!(slots_from_text(""), default_slots());
        let odd = slots_from_text("Mortar,Mortar,Gone\n");
        assert_eq!((odd[0][0].is_some(), odd[0][1], odd[0][2]), (true, None, None));
    }

    #[test]
    fn each_buy_is_one_more_use() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 3);
        g.sp = 10;
        for c in [Card::Paratroopers, Card::Paratroopers, Card::Vehicle(VKind::Helicopter), Card::Vehicle(VKind::Helicopter)] {
            g.buy(c).unwrap();
        }
        g.outbreaks.clear();
        g.start();
        let at = p(100.0, 450.0);
        for left in [1, 0] {
            g.use_card(Card::Paratroopers, at, at).unwrap();
            g.use_card(Card::Vehicle(VKind::Helicopter), at, at).unwrap();
            assert_eq!(g.uses_left(Card::Paratroopers), left);
        }
        assert_eq!((g.drops.len(), g.vehicles.len()), (2, 2));
    }

    #[test]
    fn paratroopers_clear_their_landing_spot() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 3);
        g.tune.die_out_count = 0;
        g.sp = 10;
        g.buy(Card::Paratroopers).unwrap();
        g.outbreaks.clear();
        g.start();
        // A packed crowd right under the drop, free to walk and bite.
        for i in 0..150 {
            g.spawn_zombie(p(120.0 + (i % 30) as f32 * 2.0, 440.0 + (i / 30) as f32 * 4.0));
        }
        g.use_card(Card::Paratroopers, p(120.0, 450.0), p(180.0, 450.0)).unwrap();
        step(&mut g, (15.0 / DT) as usize);
        assert!(g.officers.len() >= 15, "{} of 20 lived, {} zombies left", g.officers.len(), g.zombies.len());
    }

    #[test]
    fn paratroopers_fly_in_and_land_along_the_line() {
        let mut g = Game::new(crate::sim::tests::test_map(), 0, 3);
        g.tune.die_out_count = 0;
        g.sp = 10;
        g.buy(Card::Paratroopers).unwrap();
        g.outbreaks.clear();
        g.start();
        // Across the river, which runs from x 280 to 320.
        g.use_card(Card::Paratroopers, p(200.0, 200.0), p(400.0, 200.0)).unwrap();
        assert!(!g.on_map(g.drops[0].plane()), "comes from off the map");
        step(&mut g, (PARA_ARRIVAL / DT) as usize - 2);
        assert!(g.officers.is_empty());
        step(&mut g, (8.0 / DT) as usize);
        assert_eq!(g.officers.len(), 20);
        assert!(g.officers.iter().all(|o| g.walkable(g.cell(o.pos))), "open ground only");
        let (lo, hi) = g.officers.iter().fold((f32::MAX, 0.0f32), |a, o| (a.0.min(o.pos.x), a.1.max(o.pos.x)));
        assert!(lo < 220.0 && hi > 380.0, "spread along the line: {lo} to {hi}");
        step(&mut g, (20.0 / DT) as usize);
        assert!(g.drops.is_empty());
    }
}
