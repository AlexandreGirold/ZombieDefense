//! Game rules and simulation. No graphics here, so it can be tested and benchmarked headless.
//!
//! Path finding lives in nav.rs: a shared field towards people far away, eyes and ears up close.

use crate::map::{area, fill_line, fill_poly, p, point_in, Ability, Map, Terrain, CELL, P};
use crate::tuning::{self, Tuning};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Mosh pit pull radius in metres, countdown in seconds, and how many it can trap.
pub const PIT_RADIUS: f32 = 50.0;
pub const PIT_TIME: f32 = 10.0;
const PIT_PULL: usize = 150;

pub const DT: f32 = 0.05;
/// `Civ::goal` of someone on the run from a broken zone to another one.
const EVACUATING: u16 = u16::MAX;
/// Ran into a wall while fleeing: make for the nearest gate, whatever is that way.
const TO_GATE: u16 = u16::MAX - 1;
/// Walkable m² below which a stage gets a single outbreak (Helsinki stage 1).
const SMALL_STAGE: f32 = 250_000.0;
pub const MAX_ZONES: usize = 4;
pub const MAX_COVERAGE: f32 = 0.30;
pub const MAX_LINE_WALL: f32 = 300.0;
pub const GATE_COST: i32 = 50;
/// What one gate costs to take to level 2, 3 and 4. Its health is the wall's at that level.
pub const GATE_UPGRADE: [i32; 3] = [50, 100, 200];
pub const CORRIDOR_WIDTH: f32 = 150.0;
pub const MIN_GATE_WALL: f32 = 20.0;
const OUTBREAK_GAP: f32 = 60.0;
/// Ground joined to fewer cells than this (27,000 m2), and not on the water, is a yard shut in by buildings.
const YARD: usize = 3000;

const WALL_HP: [f32; 4] = [1200.0, 3600.0, 7200.0, 14400.0];
const UNREACHED: u32 = u32::MAX;
const BUCKET: f32 = 30.0;
/// Seconds a sniper is blind after being turned in battle.
const REAIM_BLACKOUT: f32 = 7.0;
const SPECIAL_CELL: f32 = 1000.0;

#[derive(Clone)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.max(1))
    }
    pub fn f(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Planning,
    Battle,
    Won,
    Lost,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Garrison,
    Mortar,
    Sniper,
    Turret,
    Spikes,
    Mine,
    C4,
    Railgun,
    Howitzer,
    Mlrs,
    FireMortar,
    GasMortar,
    ChemMine,
    Napalm,
    Oil,
}

impl Kind {
    pub fn on_roof(self) -> bool {
        !matches!(self, Kind::Spikes | Kind::Mine | Kind::C4 | Kind::ChemMine | Kind::Napalm | Kind::Oil)
    }
    pub fn name(self) -> &'static str {
        match self {
            Kind::Garrison => "Garrison",
            Kind::Mortar => "Mortar",
            Kind::Sniper => "Sniper",
            Kind::Turret => "Turret",
            Kind::Spikes => "Spikes",
            Kind::Mine => "Mine Field",
            Kind::C4 => "C4",
            Kind::Railgun => "Railgun",
            Kind::Howitzer => "Howitzer",
            Kind::Mlrs => "MLRS",
            Kind::FireMortar => "Fire Mortar",
            Kind::GasMortar => "Gas Mortar",
            Kind::ChemMine => "Chemical Mine",
            Kind::Napalm => "Napalm Drum",
            Kind::Oil => "Oil Slick",
        }
    }

    /// Half the field of fire of a weapon that is aimed by hand.
    pub fn cone(self) -> Option<f32> {
        match self {
            Kind::Sniper => Some(15f32.to_radians()),
            Kind::Railgun => Some(5f32.to_radians()),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct Unit {
    pub kind: Kind,
    pub pos: P,
    pub building: Option<usize>,
    pub level: usize,
    pub base: i32,
    /// Cash spent on it, returned on refund.
    pub paid: i32,
    pub aim: f32,
    pub ammo: u32,
    pub reloads: u32,
    pub cooldown: f32,
    pub fuse: Option<f32>,
    pub dead: bool,
    pub kills: u32,
}

#[derive(Clone)]
pub struct Zone {
    pub poly: Vec<P>,
    /// false: a standalone wall (open polyline, no reloads, no zone slot).
    pub closed: bool,
    pub level: usize,
    pub paid: i32,
    /// Build price without upgrades.
    pub base: i32,
    pub breached: bool,
    pub people: u32,
    pub land: f32,
}

#[derive(Clone, Copy)]
pub struct Gate {
    pub at: P,
    /// Upgrades bought for this gate alone, 0 to 3. Upgrading its wall does not change it.
    pub level: usize,
    pub paid: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mutant {
    Plain,
    Explosive,
    Shielded,
    Swimmer,
    Giant,
    /// The last two are only made by a zombie player.
    Runner,
    Screamer,
}

#[derive(Clone, Copy, Debug)]
pub struct Pit {
    pub pos: P,
    /// Seconds until the trapped zombies mutate.
    pub left: f32,
}

#[derive(Clone, Copy)]
pub struct Zombie {
    pub kind: Mutant,
    /// 0..1 between the tuned minimum and maximum speed.
    roll: f32,
    pub pos: P,
    speed: f32,
    off: P,
    /// Heading, and who it is after while `lock` seconds last.
    dir: P,
    prey: P,
    lock: f32,
    pub damage: f32,
    pub stun: f32,
    /// A swimmer or pit already moved it this step.
    moved: bool,
    /// The zombie player's rally it is following (index plus one), 0 for none.
    rally: u8,
}

#[derive(Clone, Copy)]
pub struct Civ {
    pub pos: P,
    off: P,
    /// The order they follow (index into `goals` plus one), 0 for none, or `EVACUATING`.
    goal: u16,
    /// Where they are running.
    dir: P,
    pub panic: f32,
}

pub const TALLY: [&str; 12] = ["Police", "Paratroopers", "Militia", "Vehicles", "Garrison", "Airstrike", "Cruise Missile", "Cluster Bomb", "Fire Bomb", "Nuke", "The Cure", "Demolition"];

/// Who gets the kills of a blast or a fire.
#[derive(Clone, Copy, PartialEq)]
pub enum By {
    Nobody,
    Unit(usize),
    /// A row of `TALLY`.
    Tally(usize),
    Vehicle(VKind),
}

#[derive(Clone)]
pub struct Officer {
    pub pos: P,
    cooldown: f32,
    pub dead: bool,
    /// Index + 1 into `specials` of the police station that sent them, 0 for paratroopers.
    station: u16,
    medic_used: bool,
}

/// A special building that made it under the per-cell cap.
#[derive(Clone)]
pub struct Special {
    pub building: usize,
    pub ability: Ability,
    pub pos: P,
    /// Area radius in metres; blast radius for Explosive; 0 for Police.
    pub radius: f32,
    /// Wholly inside an intact zone (Explosive: not yet blown up).
    pub active: bool,
    pub destroyed: bool,
    /// Police: hunt the horde instead of guarding walls.
    pub pursue: bool,
    timer: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Corridor,
    Hold,
}

#[derive(Clone)]
pub struct Goal {
    pub order: Order,
    pub from: P,
    pub to: P,
    pub radius: f32,
    pub paid: i32,
    field: Vec<u32>,
}

#[derive(Clone)]
pub struct Bridge {
    pub hp: f32,
    pub max_hp: f32,
    pub down: bool,
    cells: Vec<usize>,
}

#[derive(Clone, Copy)]
pub struct Blast {
    pub at: P,
    pub radius: f32,
    pub damage: f32,
    pub delay: f32,
    /// Very big weapons (the nuke) also kill people sheltered in intact safe zones.
    pub hits_safe_zones: bool,
    /// Also damages walls and bridges, by `structure` HP.
    pub heavy: bool,
    pub structure: f32,
    pub effect: Effect,
    unit: Option<usize>,
    pub by: By,
    /// Launch point and flight time of a vehicle's shell, for drawing.
    pub from: Option<(P, f32)>,
}

impl Blast {
    /// Fired by a gun, mine or vehicle on its own, not called in by the player.
    fn automatic(&self) -> bool {
        self.unit.is_some() || self.from.is_some()
    }
}

/// What a blast leaves behind. Anything but `Damage` does nothing on impact and leaves a cloud.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Effect {
    Damage,
    /// Damage per second, seconds.
    Fire(f32, f32),
    Gas(f32),
    /// Seconds. Turns zombies to ash, spreading from one to the next.
    Cure(f32),
}

#[derive(Clone, Copy)]
pub struct Hazard {
    /// Lit by our own automatic weapons.
    pub wild: bool,
    pub at: P,
    pub radius: f32,
    pub left: f32,
    pub effect: Effect,
    by: By,
}

#[derive(Clone, Copy)]
pub enum Fx {
    Shot(P, P),
    Boom(P, f32),
    /// A shell or rocket leaving; only heard.
    Launch(P),
}

/// Behind a lock rather than a `RefCell` so that threads can share the game while zombies walk.
#[derive(Default)]
struct SightCache(Mutex<HashMap<[u32; 4], Arc<Sight>>>);

impl Clone for SightCache {
    fn clone(&self) -> Self {
        SightCache(Mutex::new(self.0.lock().unwrap().clone()))
    }
}

#[derive(Clone)]
pub struct Game {
    pub map: Arc<Map>,
    pub gw: usize,
    pub gh: usize,
    pub terrain: Vec<Terrain>,
    /// Building index + 1 for building cells (also under roads carved through them).
    building_at: Vec<u32>,
    sights: SightCache,
    pub wall_hp: Vec<f32>,
    /// The wall and gate cells as built, so that a big map need not be searched for them.
    built: Vec<usize>,
    /// Upgrade level each wall or gate cell was built at.
    cell_level: Vec<u8>,
    /// Index into `zones` for wall cells.
    wall_zone: Vec<u16>,
    /// Second owner of a shared wall cell, else the same as `wall_zone`.
    wall_zone2: Vec<u16>,
    /// Clusters of touching safe zones (one slot each) and distinct enclosed land cells.
    slots: usize,
    covered: usize,
    pub gate: Vec<bool>,
    /// Zone index + 1 for cells inside a safe zone.
    pub inside: Vec<u16>,
    spikes: Vec<bool>,
    pub zones: Vec<Zone>,
    /// Wall and gate cells that have been chewed or blown through.
    pub breaches: Vec<P>,
    /// The first wall or gate to go: when, which side of its zone, and whether it was a gate.
    pub fell: Option<(f32, &'static str, bool)>,
    pub gates: Vec<Gate>,
    pub goals: Vec<Goal>,
    pub units: Vec<Unit>,
    pub bridges: Vec<Bridge>,
    /// Damage taken per building, infinite once it has fallen.
    building_dmg: Vec<f32>,
    /// When an explosion last hurt each wall cell (our pause between two, see docs/CHOICES.md).
    blown: std::collections::HashMap<usize, f32>,
    /// Fallen buildings, and where toppled towers lie.
    pub ruins: Vec<usize>,
    pub strips: Vec<[P; 4]>,
    pub civs: Vec<Civ>,
    pub zombies: Vec<Zombie>,
    pub officers: Vec<Officer>,
    pub vehicles: Vec<Vehicle>,
    pub outbreaks: Vec<P>,
    /// The bitten and when they stand up.
    pub rising: Vec<(f32, P)>,
    /// How far into the current step `step_part` has got.
    part: u8,
    pub blasts: Vec<Blast>,
    pub hazards: Vec<Hazard>,
    pub fx: Vec<Fx>,
    pub phase: Phase,
    pub cash: i32,
    pub sp: u32,
    /// What the loadout has in its three rows.
    pub equipped: Slots,
    /// Skill points this stage granted before the panel's extra.
    pub sp_base: u32,
    /// Card levels bought, and uses spent this battle, by `Card::index`.
    pub loadout: [u8; 19],
    used: [u32; 19],
    /// Paratroopers go after the horde instead of holding where they are.
    pub pursue: bool,
    to_horde: Vec<u32>,
    /// Walk back into a zone, for police called off the hunt while outside.
    to_home: Vec<u32>,
    pub rallies: Vec<(P, f32)>,
    pub drops: Vec<loadout::Drop>,
    pub time: f32,
    pub tick: u64,
    pub initial_civs: usize,
    pub walkable_land: f32,
    pub kills: u32,
    /// Kills not credited to a unit, in `TALLY` order.
    pub tally: [u32; TALLY.len()],
    /// The "Vehicles" row of `tally`, by kind.
    pub vehicle_kills: [u32; 8],
    /// Set whenever walls or terrain change, so the renderer can refresh.
    pub dirty: bool,
    pub rng: Rng,
    pub specials: Vec<Special>,
    /// Civilians flown or railed out; they count as saved.
    pub airlifted: u32,
    /// Wall cells bitten in the last step, and the distance to them for police.
    attacked: Vec<usize>,
    to_attack: Vec<u32>,
    prey: Vec<u32>,
    senses: nav::Senses,
    sweep: nav::Sweep,
    swim_sweep: nav::Sweep,
    horde_sweep: nav::Sweep,
    home_sweep: nav::Sweep,
    pub tune: Tuning,
    to_gate: Vec<u32>,
    /// Walk from the nearest gate into its zone.
    from_gate: Vec<u32>,
    zombies_at: Vec<u8>,
    /// The cells of `zombies_at` that are not zero, so clearing it does not walk the whole map.
    zombie_cells: Vec<usize>,
    /// The exploding zombies, listed with the grid: guns look for them first.
    boomers: Vec<usize>,
    bucket_start: Vec<u32>,
    bucket_items: Vec<u32>,
    stalled: f32,
    last_infection: f32,
    /// The last stragglers are dropping dead.
    pub dying_out: bool,
    /// 1-based, see `stage_count`.
    pub stage: usize,
    pub pits: Vec<Pit>,
    pit_timer: f32,
    /// Cells inside the current stage.
    play: Vec<bool>,
    /// Flow field towards people that may cross water.
    swim: Vec<u32>,
    speeds: (f32, f32),
    /// The zombie player of a two-player round.
    pub horde: Option<horde::Horde>,
    /// Stage-1 civilian count and seed, for the next stage.
    civ_base: usize,
    seed: u64,
    pub rules: Rules,
    pub locked: Locks,
    /// Adaptive: the whole crowd, of which `civs` started as the first part.
    reserve: Vec<Civ>,
    /// The crowd the cash grant was worked out from.
    budget_civs: usize,
    recharging: [f32; 19],
    /// What `refund_all` returns to, and the tuned parts of it.
    base_cash: i32,
    granted_cash: i32,
    granted_sp: u32,
    /// What the stages before this one grant, for a stage opened on its own.
    earlier_cash: i32,
    earlier_sp: u32,
}

/// Damage of one hit or shell: upgrades make the big shells hit harder.
pub fn hit_damage(tune: &Tuning, kind: Kind, level: usize) -> f32 {
    let up = if matches!(kind, Kind::Mortar | Kind::Howitzer | Kind::Mlrs) { [1.0, 3.0, 6.0, 12.0][level] } else { 1.0 };
    tune.weapons[kind as usize].damage * up
}

pub fn magazine(tune: &Tuning, kind: Kind, level: usize) -> u32 {
    let base = tune.weapons[kind as usize].magazine;
    match kind {
        Kind::Garrison | Kind::Turret | Kind::Railgun | Kind::FireMortar | Kind::GasMortar => base * [1, 3, 6, 12][level],
        _ => base,
    }
}

fn upgrade_price(kind: Kind, base: i32, level: usize) -> i32 {
    match kind {
        Kind::Garrison => (base as f32 * 0.5).round() as i32,
        _ => base * [2, 3, 6][level],
    }
}

/// Flat price per wall level: half the build price.
fn wall_upgrade_price(base: i32) -> i32 {
    (base / 2).max(1)
}

fn angle_between(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(std::f32::consts::TAU);
    d.min(std::f32::consts::TAU - d)
}

pub fn sides_cross(poly: &[P]) -> bool {
    let turn = |a: P, b: P, c: P| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let n = poly.len();
    let side = |i: usize| (poly[i], poly[(i + 1) % n]);
    // Neighbouring sides share a corner and cannot cross.
    (0..n).any(|i| {
        (i + 2..n).filter(|&j| i > 0 || j < n - 1).any(|j| {
            let ((a, b), (c, d)) = (side(i), side(j));
            turn(a, b, c) * turn(a, b, d) < 0.0 && turn(c, d, a) * turn(c, d, b) < 0.0
        })
    })
}

pub fn segment_dist(q: P, a: P, b: P) -> f32 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let t = (((q.x - a.x) * dx + (q.y - a.y) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    q.dist(p(a.x + dx * t, a.y + dy * t))
}

#[cfg(test)]
pub(crate) mod tests;

#[cfg(test)]
mod rooftop_tests;

#[cfg(test)]
mod special_tests;

#[cfg(test)]
mod bench;

mod setup;
mod specials;
mod grid;
mod walls;
mod units;
mod battle;
mod combat;
mod civs;
mod zombies;
mod sight;
pub use setup::{BADGES, badge_steps, civ_base, stage_badge};
#[cfg(test)]
pub use setup::starting_cash;
pub use sight::Sight;

#[path = "reshape.rs"]
mod reshape;
#[path = "modes.rs"]
mod modes;
pub use modes::{Locks, Mode, Mutator, Rules, LOCKED};

#[path = "nav.rs"]
mod nav;

#[path = "horde.rs"]
pub mod horde;
use nav::{steps, STRAIGHT};

#[cfg(test)]
mod height_tests;

#[path = "loadout.rs"]
mod loadout;
pub use loadout::{slots_from_text, slots_to_text, starting_sp, PARA_ARRIVAL, Card, Deploy, Item, Perk, Slots, ROWS, CALL_RADIUS, CLUSTER_RADIUS, MAX_LEVEL};
#[cfg(test)]
pub use loadout::default_slots;

#[path = "vehicles.rs"]
mod vehicles;
pub use vehicles::{Stance, VKind, Vehicle, HULL};

#[cfg(test)]
#[path = "balance.rs"]
mod balance;

#[cfg(test)]
#[path = "stage1_bot.rs"]
mod stage1_bot;

#[cfg(test)]
#[path = "gap_tests.rs"]
mod gap_tests;

#[cfg(test)]
#[path = "navbench.rs"]
mod navbench;

#[cfg(test)]
mod paris_river;

#[cfg(test)]
mod stage_and_tuning_tests;

#[cfg(test)]
mod review_tests;

#[cfg(test)]
mod bug_tests;

#[cfg(test)]
mod horde_bench;

#[cfg(test)]
mod behaviour_tests;

#[cfg(test)]
mod cover_tests;
