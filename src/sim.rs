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
/// Stage 1 opens gently: each horde is this share of `outbreak_size`.
const FIRST_STAGE_HORDE: f32 = 0.4;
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

/// Closes the yards: nobody can walk in or out, so whoever is put there (officers, paratroopers,
/// zombies, people) stays for good.
fn fill_yards(terrain: &mut [Terrain], w: usize) {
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
struct SightCache(Mutex<HashMap<[u32; 3], Arc<Sight>>>);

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
    pub gates: Vec<Gate>,
    pub goals: Vec<Goal>,
    pub units: Vec<Unit>,
    pub bridges: Vec<Bridge>,
    /// Damage taken per building, infinite once it has fallen.
    building_dmg: Vec<f32>,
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
    pub tune: Tuning,
    to_gate: Vec<u32>,
    /// Walk from the nearest gate into its zone.
    from_gate: Vec<u32>,
    zombies_at: Vec<u8>,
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
}

/// People on stage 1, by its area: a tiny map would be lost at once under a big crowd.
pub fn civ_base(map: &Map) -> usize {
    let km2 = map.stages.first().map_or(map.w * map.h, |s| area(s)) / 1e6;
    ((60_000.0 * km2) as usize).clamp(10_000, tuning::STAGE_ONE_PEOPLE_MAX)
}

pub fn starting_cash(civs: usize, tune: &Tuning) -> i32 {
    let (civs, half) = (civs as f64, tune.cash_half.max(1) as f64);
    (tune.cash_base as f64 + tune.cash_crowd as f64 * civs / (civs + half)).round() as i32
}

fn grant(civs: usize, tune: &Tuning, rules: &Rules) -> i32 {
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
        g
    }

    /// The map's `A` polygons, then the whole map.
    pub fn stage_count(&self) -> usize {
        self.map.stages.len() + 1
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
        g.zones = self.zones.clone();
        g.zones.iter_mut().for_each(|z| (z.breached, z.people) = (false, 0));
        g.gates = self.gates.clone();
        g.goals = self.goals.clone();
        g.units = self.units.iter().filter(|u| !u.dead).cloned().collect();
        g.vehicles = self.vehicles.iter().filter(|v| v.kind == VKind::Battleship).cloned().collect();
        g.vehicles.iter_mut().for_each(|v| (v.ammo, v.rearm) = (self.tune.vehicles[VKind::Battleship as usize].ammo, 0.0));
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
            if let Some(old) = self.specials.iter().find(|o| o.building == s.building) {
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

    fn build(map: Arc<Map>, civ_base: usize, seed: u64, stage: usize, tune: Tuning, rules: Rules) -> Game {
        let stage = stage.clamp(1, map.stages.len() + 1);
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
            (civ_base as f64 * r / (1.0 + (r - 1.0) * (civ_base as f64 / tuning::LATER_PEOPLE_LEVEL).min(1.0))).round() as usize
        };
        let civs = people(land(&play));
        let crowded = |civs: usize| (civs as f32 * rules.crowd()).round() as usize;
        let earlier_cash = (1..stage).map(|k| grant(crowded(people(land(&mask(k)))), &tune, &rules)).sum();
        let walkable_land = land(&play) as f32 * CELL * CELL;
        let (crowd, civs) = (civs, crowded(civs));
        let cash = grant(civs, &tune, &rules);
        let mut g = Game {
            building_dmg: vec![0.0; map.buildings.len()],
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
            pursue: false,
            to_horde: Vec::new(),
            to_home: Vec::new(),
            rallies: Vec::new(),
            drops: Vec::new(),
            time: 0.0,
            tick: 0,
            initial_civs: civs,
            walkable_land,
            kills: 0,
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
            granted_sp: tune.skill_points,
            tune,
        };
        g.populate(crowd);
        if rules.mode == Mode::Adaptive {
            g.reserve = g.civs.clone();
            g.civs.truncate(civs);
            g.initial_civs = civs;
        }
        g.init_specials();
        if rules.has(Mutator::Landmark) {
            g.add_landmarks();
        }
        let extra = if rules.has(Mutator::NoZones) { 1.25 } else { 1.0 };
        let counted = (g.initial_civs as f32 * tuning::SP_PEOPLE_SCALE).round() as usize;
        g.sp_base = (starting_sp(counted) as f32 * extra).round() as u32 + (rules.veteran >= 1) as u32;
        g.sp = g.sp_base + g.tune.skill_points;
        g
    }

    // ---------------------------------------------------------------- special buildings

    /// At most 2 of each class per 1000 m cell, largest footprints first.
    fn init_specials(&mut self) {
        let map = self.map.clone();
        let mut all = map.specials.clone();
        all.sort_by(|a, b| map.buildings[b.0].area.total_cmp(&map.buildings[a.0].area));
        let mut per_cell = std::collections::HashMap::<(i32, i32, &str), u8>::new();
        for (building, ability) in all {
            let b = &map.buildings[building];
            let n = per_cell.entry(((b.center.x / SPECIAL_CELL) as i32, (b.center.y / SPECIAL_CELL) as i32, ability.class())).or_insert(0);
            if !self.play[self.cell(b.center)] || *n >= 2 || self.specials.iter().any(|s| s.building == building) {
                continue;
            }
            *n += 1;
            let radius = self.special_radius(ability, building);
            let active = ability == Ability::Explosive || ability.roof();
            self.specials.push(Special { building, ability, pos: b.center, radius, active, destroyed: false, pursue: false, timer: 0.0 });
        }
    }

    /// Area radius (blast radius for Explosive), growing with the stage's land area.
    fn special_radius(&self, ability: Ability, building: usize) -> f32 {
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
                let poly = &self.map.buildings[building].poly;
                let span = |f: fn(&P) -> f32| poly.iter().map(f).fold(f32::MIN, f32::max) - poly.iter().map(f).fold(f32::MAX, f32::min);
                return (self.tune.weapons[tuning::FUEL].radius + 4.0 * span(|q| q.x).min(span(|q| q.y))).min(350.0);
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

    fn update_specials(&mut self) {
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
    fn doorstep(&self, building: usize) -> Option<P> {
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

    fn run_specials(&mut self) {
        for i in 0..self.specials.len() {
            let s = &mut self.specials[i];
            let period = match s.ability {
                Ability::Police => 2.0,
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
                if self.officers.iter().filter(|o| o.station == station).count() < 100 {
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
            for c in 0..self.wall_hp.len() {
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
            self.flood(&mut field, sources.into_iter(), UNREACHED - 1, |g, _, b| g.walkable(b));
            self.to_attack = field;
        }
    }

    // ---------------------------------------------------------------- grid helpers

    pub fn cell(&self, q: P) -> usize {
        let x = ((q.x / CELL) as isize).clamp(0, self.gw as isize - 1) as usize;
        let y = ((q.y / CELL) as isize).clamp(0, self.gh as isize - 1) as usize;
        y * self.gw + x
    }

    /// One point per damaged stretch: breaches, and walls or gates low on health.
    pub fn alerts(&self) -> Vec<P> {
        let low = (0..self.wall_hp.len())
            .filter(|&c| self.wall_hp[c] > 0.0 && self.wall_hp[c] <= self.tune.wall_warning * self.full_hp(c))
            .map(|c| self.center(c));
        let mut out: Vec<P> = Vec::new();
        for q in self.breaches.iter().copied().chain(low) {
            if out.iter().all(|o| o.dist(q) > 15.0) {
                out.push(q);
            }
        }
        out
    }

    /// Keeps a point on the map.
    pub fn clamp(&self, q: P) -> P {
        p(q.x.clamp(0.0, self.map.w - 0.1), q.y.clamp(0.0, self.map.h - 0.1))
    }

    pub fn center(&self, c: usize) -> P {
        p(((c % self.gw) as f32 + 0.5) * CELL, ((c / self.gw) as f32 + 0.5) * CELL)
    }

    pub fn open_terrain(&self, c: usize) -> bool {
        self.play[c] && matches!(self.terrain[c], Terrain::Ground | Terrain::Bridge)
    }

    fn walkable(&self, c: usize) -> bool {
        self.open_terrain(c) && self.wall_hp[c] <= 0.0
    }

    /// Police, paratroopers and hunters also use gates, both ways. Zombies still have to break them.
    fn officer_open(&self, c: usize) -> bool {
        self.walkable(c) || self.gate[c] && self.open_terrain(c)
    }

    /// Civilians may also enter gates, but never leave a zone through one.
    fn civ_step(&self, from: usize, to: usize) -> bool {
        self.walkable(to) || (self.gate[to] && (self.may_enter(from, to) || self.zones[self.wall_zone[to] as usize].breached)) || self.gate[from] && self.open_terrain(to) && self.wall_hp[to] <= 0.0
    }

    fn may_enter(&self, from: usize, gate: usize) -> bool {
        let z = self.wall_zone[gate] as usize;
        let here = self.inside[from] as usize;
        // Standalone walls have no inside; another zone's gate (castle) opens while that zone holds.
        !self.zones[z].closed || here == 0 || here != z + 1 && !self.zones[z].breached
    }

    /// 8 neighbours, without cutting corners past blocked cells.
    fn neighbors(&self, c: usize, pass: impl Fn(usize, usize) -> bool, mut f: impl FnMut(usize)) {
        let (w, h) = (self.gw, self.gh);
        let (x, y) = (c % w, c / w);
        let l = x > 0 && pass(c, c - 1);
        let r = x + 1 < w && pass(c, c + 1);
        let u = y > 0 && pass(c, c - w);
        let d = y + 1 < h && pass(c, c + w);
        if l {
            f(c - 1)
        }
        if r {
            f(c + 1)
        }
        if u {
            f(c - w)
        }
        if d {
            f(c + w)
        }
        if l && u && pass(c, c - w - 1) {
            f(c - w - 1)
        }
        if r && u && pass(c, c - w + 1) {
            f(c - w + 1)
        }
        if l && d && pass(c, c + w - 1) {
            f(c + w - 1)
        }
        if r && d && pass(c, c + w + 1) {
            f(c + w + 1)
        }
    }

    // ---------------------------------------------------------------- setup

    fn populate(&mut self, count: usize) {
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

    /// Cells along a segment, 4-connected so nothing slips through diagonally.
    fn line_cells(&self, a: P, b: P, out: &mut Vec<usize>) {
        let steps = (a.dist(b) / (CELL * 0.25)).ceil().max(1.0) as usize;
        let mut last: Option<usize> = None;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let c = self.cell(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
            if let Some(l) = last {
                if l != c && l % self.gw != c % self.gw && l / self.gw != c / self.gw {
                    out.push((l / self.gw) * self.gw + c % self.gw);
                }
            }
            if last != Some(c) {
                out.push(c);
            }
            last = Some(c);
        }
    }

    pub fn edges(poly: &[P], closed: bool) -> impl Iterator<Item = (P, P)> + '_ {
        let n = poly.len();
        (0..if closed { n } else { n.saturating_sub(1) }).map(move |i| (poly[i], poly[(i + 1) % n]))
    }

    /// Cost, newly enclosed land and paid wall length of a would-be zone. Buildings along the outline
    /// are free wall, and so are walls already shared with a safe zone.
    pub fn quote_wall(&self, poly: &[P], closed: bool) -> (i32, f32, f32) {
        let mut length = 0.0;
        for (a, b) in Self::edges(poly, closed) {
            let steps = (a.dist(b) / 2.0).ceil().max(1.0) as usize;
            for i in 0..steps {
                let t = (i as f32 + 0.5) / steps as f32;
                let q = p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                let shared = closed && self.gate_cells(q).iter().any(|&c| self.zones[self.wall_zone[c] as usize].closed);
                if !matches!(self.terrain[self.cell(q)], Terrain::Building | Terrain::Rubble) && !shared {
                    length += a.dist(b) / steps as f32;
                }
            }
        }
        if !closed {
            return ((25.0 + 0.75 * length / 2.0).round() as i32, 0.0, length);
        }
        let mut land = 0.0;
        fill_poly(poly, 1.0 / CELL, self.gw, self.gh, |x, y| {
            let c = y * self.gw + x;
            if self.play[c] && self.terrain[c] != Terrain::Water && self.inside[c] == 0 {
                land += CELL * CELL;
            }
        });
        // Zones within 10 m share one land charge.
        let near = |a: &[P], b: &[P]| a.iter().any(|&q| point_in(b, q) || Self::edges(b, true).any(|(u, v)| segment_dist(q, u, v) <= 10.0));
        let old: f32 = self.zones.iter().filter(|z| z.closed && (near(poly, &z.poly) || near(&z.poly, poly))).map(|z| z.land).sum();
        ((100.0 + 0.75 * length / 2.0 + 0.5 * ((old + land).sqrt() - old.sqrt())).round() as i32, land, length)
    }

    pub fn coverage(&self) -> f32 {
        self.covered as f32 * CELL * CELL / self.walkable_land.max(1.0)
    }

    /// Safe zone slots in use; touching zones share one.
    pub fn zone_count(&self) -> usize {
        self.slots
    }

    fn touches_zone(&self, poly: &[P]) -> bool {
        let mut cells = Vec::new();
        for (a, b) in Self::edges(poly, true) {
            self.line_cells(a, b, &mut cells);
        }
        cells.iter().any(|&c| self.gate_cells(self.center(c)).iter().any(|&n| self.zones[self.wall_zone[n] as usize].closed))
    }

    fn planning(&self) -> Result<(), &'static str> {
        if self.phase == Phase::Planning {
            Ok(())
        } else {
            Err("Only during planning")
        }
    }

    fn pay(&mut self, cost: i32) -> Result<(), &'static str> {
        if cost > self.cash {
            return Err("Not enough cash");
        }
        self.cash -= cost;
        Ok(())
    }

    pub fn add_wall(&mut self, poly: Vec<P>, closed: bool) -> Result<(), &'static str> {
        self.planning()?;
        if closed && self.rules.has(Mutator::NoZones) {
            return Err("No safe zones under this mutator");
        }
        if poly.len() < if closed { 3 } else { 2 } {
            return Err("Need more corners");
        }
        // Corners past the edge land on it.
        let poly: Vec<P> = poly.into_iter().map(|q| self.into_stage(q)).collect();
        let (cost, land, length) = self.quote_wall(&poly, closed);
        if closed && sides_cross(&poly) {
            return Err("The sides cross");
        }
        if closed {
            if self.zone_count() >= self.max_zones() && !self.touches_zone(&poly) {
                return Err("No safe zone slot left");
            }
            if self.coverage() + land / self.walkable_land > self.max_coverage() || area(&poly) < 50.0 {
                return Err("Over the max coverage (or too small)");
            }
        } else if length + self.zones.iter().filter(|z| !z.closed).map(|z| self.quote_wall(&z.poly, false).2).sum::<f32>() > self.max_line_wall() {
            return Err("Standalone walls are at their length cap");
        }
        self.pay(cost)?;
        self.zones.push(Zone { poly, closed, level: 0, paid: cost, base: cost, breached: false, people: 0, land });
        self.rebuild_walls();
        Ok(())
    }

    fn rebuild_walls(&mut self) {
        self.breaches.clear();
        self.wall_hp.fill(0.0);
        self.cell_level.fill(0);
        self.wall_zone.fill(0);
        self.wall_zone2.fill(0);
        let mut group: Vec<usize> = (0..self.zones.len()).collect();
        self.gate.fill(false);
        self.inside.fill(0);
        let mut cells = Vec::new();
        let zones = self.zones.clone();
        // Largest first, so a nested zone keeps its own interior.
        let mut order: Vec<usize> = (0..zones.len()).collect();
        order.sort_by(|&a, &b| area(&zones[b].poly).total_cmp(&area(&zones[a].poly)));
        for zi in order {
            let z = &zones[zi];
            if z.closed {
                let (gw, gh) = (self.gw, self.gh);
                fill_poly(&z.poly, 1.0 / CELL, gw, gh, |x, y| self.inside[y * gw + x] = zi as u16 + 1);
            }
            cells.clear();
            for (a, b) in Self::edges(&z.poly, z.closed) {
                self.line_cells(a, b, &mut cells);
            }
            for &c in &cells {
                // Shared walls keep the strongest upgrade.
                if matches!(self.terrain[c], Terrain::Building | Terrain::Rubble) {
                    continue;
                }
                if z.closed {
                    for n in self.gate_cells(self.center(c)) {
                        let o = self.wall_zone[n] as usize;
                        if o != zi && zones[o].closed {
                            let (from, to) = (group[o], group[zi]);
                            group.iter_mut().filter(|g| **g == from).for_each(|g| *g = to);
                        }
                    }
                }
                let other = (self.wall_hp[c] > 0.0).then(|| self.wall_zone[c]).filter(|&o| o != zi as u16);
                if WALL_HP[z.level] >= self.wall_hp[c] {
                    self.wall_hp[c] = WALL_HP[z.level];
                    self.cell_level[c] = z.level as u8;
                    self.wall_zone[c] = zi as u16;
                    self.wall_zone2[c] = other.unwrap_or(zi as u16);
                } else if other.is_some() {
                    self.wall_zone2[c] = zi as u16;
                }
            }
        }
        self.slots = (0..zones.len()).filter(|&i| zones[i].closed).map(|i| group[i]).collect::<std::collections::HashSet<_>>().len();
        self.covered = (0..self.inside.len()).filter(|&c| self.inside[c] > 0 && self.play[c] && self.terrain[c] != Terrain::Water).count();
        for g in self.gates.clone() {
            for c in self.gate_cells(g.at) {
                self.gate[c] = true;
                (self.cell_level[c], self.wall_hp[c]) = (g.level as u8, WALL_HP[g.level]);
            }
        }
        self.update_specials();
        self.reprice_units();
        self.walls_changed();
    }

    /// Roof guns outside every safe zone cost 20% more, upgrades included.
    fn surcharged(&self, pos: P, cost: i32) -> i32 {
        if self.inside[self.cell(pos)] == 0 {
            (cost as f32 * 1.2).round() as i32
        } else {
            cost
        }
    }

    /// What a unit costs in total where it stands: surcharge, minus a Budget building's 20% off placement.
    fn price(&self, kind: Kind, pos: P, base: i32, upgrades: i32) -> i32 {
        let (full, placement) = if kind.on_roof() { (self.surcharged(pos, base + upgrades), self.surcharged(pos, base)) } else { (base, base) };
        let full = if self.coverage_by(Ability::Budget, pos) > 0 { full - (placement as f32 * 0.2).round() as i32 } else { full };
        let full = if kind.on_roof() && self.roof_has(self.building_under(pos), Ability::Discount) {
            (full as f32 * 0.4).round() as i32
        } else {
            full
        };
        if self.rules.has(Mutator::Recharging) { (full as f32 * 1.4).round() as i32 } else { full }
    }

    /// Walls moved: charge or return the surcharge. Cash may go negative until READY.
    fn reprice_units(&mut self) {
        for i in 0..self.units.len() {
            let u = &self.units[i];
            let upgrades: i32 = (0..u.level).map(|l| upgrade_price(u.kind, u.base, l)).sum();
            let price = self.price(u.kind, u.pos, u.base, upgrades);
            self.cash -= price - u.paid;
            self.units[i].paid = price;
        }
        self.reprice_ships();
    }

    fn gate_cells(&self, at: P) -> Vec<usize> {
        let c = self.cell(at);
        let (x, y) = ((c % self.gw) as isize, (c / self.gw) as isize);
        let mut out = Vec::new();
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (nx, ny) = (x + dx, y + dy);
                if nx >= 0 && ny >= 0 && (nx as usize) < self.gw && (ny as usize) < self.gh {
                    let n = ny as usize * self.gw + nx as usize;
                    if self.wall_hp[n] > 0.0 {
                        out.push(n);
                    }
                }
            }
        }
        out
    }

    fn walls_changed(&mut self) {
        self.dirty = true;
        self.update_specials();
        // Broadcast calls people from much further than they would walk on their own.
        let broadcast = self.specials.iter().any(|s| s.active && s.ability == Ability::Broadcast);
        let reach = if broadcast { UNREACHED - 1 } else { steps(500.0) };
        let mut field = std::mem::take(&mut self.to_gate);
        let sources: Vec<usize> = (0..self.gate.len())
            .filter(|&c| self.gate[c] && self.wall_hp[c] > 0.0)
            .filter(|&c| self.zones.get(self.wall_zone[c] as usize).is_some_and(|z| z.closed && !z.breached))
            .collect();
        // Walking away from the gate, i.e. towards the outside: the reverse of an entering step.
        // Breached interiors count as outside, so people there can fall back to an inner gate.
        let open = |g: &Game, a: usize, b: usize| {
            let z = g.inside[b] as usize;
            z == 0 || g.zones[z - 1].breached && !(g.gate[a] && z == g.wall_zone[a] as usize + 1)
        };
        // A broken zone's gates let people out again.
        let exit = |g: &Game, c: usize| g.gate[c] && g.zones[g.wall_zone[c] as usize].breached;
        self.flood(&mut field, sources.into_iter(), reach, |g, a, b| g.walkable(b) && open(g, a, b) || g.gate[b] && g.gate[a] || exit(g, b) || exit(g, a) && g.open_terrain(b) && g.wall_hp[b] <= 0.0);
        self.to_gate = field;
        // And how deep inside each spot is.
        let mut deep = std::mem::take(&mut self.from_gate);
        let doors: Vec<usize> = (0..self.gate.len()).filter(|&c| self.gate[c] && self.wall_hp[c] > 0.0).collect();
        self.flood(&mut deep, doors.into_iter(), steps(60.0), |g, a, b| g.inside[b] > 0 && g.walkable(b) || g.gate[a] && g.gate[b]);
        self.from_gate = deep;
        for i in 0..self.goals.len() {
            let g = &self.goals[i];
            let dest = self.cell(if g.order == Order::Hold { g.from } else { g.to });
            self.goals[i].field = self.goal_field(dest);
        }
    }

    pub fn add_gate(&mut self, at: P) -> Result<(), &'static str> {
        self.planning()?;
        let c = self.gate_spot(at)?;
        self.pay(GATE_COST)?;
        self.gates.push(Gate { at: self.center(c), level: 0, paid: GATE_COST });
        self.rebuild_walls();
        Ok(())
    }

    fn full_hp(&self, c: usize) -> f32 {
        WALL_HP[self.cell_level[c] as usize]
    }

    pub fn gate_near(&self, at: P, within: f32) -> Option<usize> {
        (0..self.gates.len()).filter(|&i| self.gates[i].at.dist(at) <= within).min_by(|&a, &b| self.gates[a].at.dist(at).total_cmp(&self.gates[b].at.dist(at)))
    }

    /// Health left and full health of the gate's weakest part.
    pub fn gate_hp(&self, i: usize) -> (f32, f32) {
        let at = self.gates[i].at;
        let c = self.cell(at);
        // A chewed-through cell stops being a gate, so look for the hole itself.
        if self.breaches.iter().any(|b| (b.x - at.x).abs() < CELL * 1.5 && (b.y - at.y).abs() < CELL * 1.5) {
            return (0.0, self.full_hp(c));
        }
        let (x, y) = (c % self.gw, c / self.gw);
        let near = (y.saturating_sub(1)..(y + 2).min(self.gh)).flat_map(|y| (x.saturating_sub(1)..(x + 2).min(self.gw)).map(move |x| y * self.gw + x));
        let left = near.filter(|&n| self.gate[n]).map(|n| self.wall_hp[n].max(0.0)).fold(self.full_hp(c), f32::min);
        (left, self.full_hp(c))
    }

    /// Price of the gate's next level.
    pub fn gate_upgrade_cost(&self, i: usize) -> Option<i32> {
        GATE_UPGRADE.get(self.gates[i].level).copied()
    }

    /// Health of a gate or wall at `level` (0 to 3).
    pub fn level_hp(level: usize) -> f32 {
        WALL_HP[level.min(3)]
    }

    pub fn upgrade_gate(&mut self, i: usize) -> Result<(), &'static str> {
        self.planning()?;
        let cost = self.gate_upgrade_cost(i).ok_or("Gate is already level 4")?;
        self.pay(cost)?;
        let g = &mut self.gates[i];
        (g.level, g.paid) = (g.level + 1, g.paid + cost);
        self.rebuild_walls();
        Ok(())
    }

    pub fn sell_gate(&mut self, i: usize) -> Result<(), &'static str> {
        self.planning()?;
        self.cash += self.gates.remove(i).paid;
        self.rebuild_walls();
        Ok(())
    }

    /// Unit vector along the wall a gate sits in.
    pub fn gate_dir(&self, at: P) -> P {
        let edge = self.zones.iter().flat_map(|z| Self::edges(&z.poly, z.closed)).min_by(|a, b| segment_dist(at, a.0, a.1).total_cmp(&segment_dist(at, b.0, b.1)));
        edge.map_or(p(1.0, 0.0), |(a, b)| p((b.x - a.x) / a.dist(b).max(0.1), (b.y - a.y) / a.dist(b).max(0.1)))
    }

    /// Every spot along the walls that takes a gate.
    pub fn gate_spots(&self) -> Vec<P> {
        let mut out = Vec::new();
        for (a, b) in self.zones.iter().flat_map(|z| Self::edges(&z.poly, z.closed)) {
            let n = (a.dist(b) / CELL).ceil().max(1.0) as usize;
            for i in 0..=n {
                let t = i as f32 / n as f32;
                if let Ok(c) = self.gate_spot(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)) {
                    out.push(self.center(c));
                }
            }
        }
        out
    }

    /// Where a gate clicked at `at` goes: there, or the nearest spot within 15 m that takes one.
    pub fn gate_snap(&self, at: P) -> P {
        match self.gate_spot(at) {
            Ok(_) | Err("There is already a gate here") => at,
            Err(_) => self.gate_spots().into_iter().filter(|q| q.dist(at) <= 15.0).min_by(|a, b| a.dist(at).total_cmp(&b.dist(at))).unwrap_or(at),
        }
    }

    /// The wall cell a gate clicked at `at` would sit on, or why there can't be one.
    pub fn gate_spot(&self, at: P) -> Result<usize, &'static str> {
        let cells = self.gate_cells(at);
        let Some(&c) = cells.iter().min_by(|a, b| self.center(**a).dist(at).total_cmp(&self.center(**b).dist(at))) else {
            // The line may be there with no wall built, where a building or rubble stands.
            let on_line = self.zones.iter().flat_map(|z| Self::edges(&z.poly, z.closed)).any(|(a, b)| segment_dist(at, a, b) <= CELL * 1.5);
            return Err(match self.terrain[self.cell(at)] {
                Terrain::Building if on_line => "This part runs through a building",
                Terrain::Rubble if on_line => "This part runs through rubble",
                _ => "Click on a wall",
            });
        };
        if self.gate[c] {
            return Err("There is already a gate here");
        }
        let q = self.center(c);
        let zone = &self.zones[self.wall_zone[c] as usize];
        let Some((a, b)) = Self::edges(&zone.poly, zone.closed).min_by(|a, b| segment_dist(q, a.0, a.1).total_cmp(&segment_dist(q, b.0, b.1))) else {
            return Err("Click on a wall");
        };
        let long = a.dist(b);
        if long < MIN_GATE_WALL {
            return Err("Gates need a wall at least 20 m long");
        }
        // Open ground across the gate's whole width (3 cells), on the wall and on both sides of it.
        let (dx, dy) = ((b.x - a.x) / long, (b.y - a.y) / long);
        let along = (q.x - a.x) * dx + (q.y - a.y) * dy;
        for t in [-1.5, -0.5, 0.5, 1.5].map(|k| along + k * CELL) {
            for side in [-5.0, 0.0, 5.0] {
                let s = p(a.x + dx * t - dy * side, a.y + dy * t + dx * side);
                let n = self.cell(s);
                if t < 0.0 || t > long {
                    return Err("Too close to a corner");
                }
                match self.terrain[n] {
                    Terrain::Building => return Err("A building is in the way"),
                    Terrain::Rubble => return Err("Rubble is in the way"),
                    Terrain::Water => return Err("No gates on water"),
                    _ => {}
                }
                if !self.play[n] || side != 0.0 && self.wall_hp[n] > 0.0 && !self.gate[n] {
                    return Err("No open ground on both sides");
                }
            }
        }
        Ok(c)
    }

    fn zone_at_wall(&self, at: P) -> Option<usize> {
        let near = self.gate_cells(at).first().map(|&c| self.wall_zone[c] as usize);
        near.or_else(|| (self.inside[self.cell(at)] as usize).checked_sub(1))
    }

    /// The first-stage checklist: a safe zone drawn, a gate in it, a garrison on a roof.
    pub fn starter_ticks(&self) -> [bool; 3] {
        [self.zones.iter().any(|z| z.closed), !self.gates.is_empty(), self.units.iter().any(|u| u.kind == Kind::Garrison)]
    }

    /// Why pressing Ready now is probably a mistake.
    pub fn ready_warning(&self) -> Option<&'static str> {
        let mut closed = self.zones.iter().filter(|z| z.closed).peekable();
        if self.rules.has(Mutator::NoZones) {
            None
        } else if closed.peek().is_none() {
            Some("No safe zone, so nobody can be saved. Press Ready again to start anyway.")
        } else if closed.any(|z| !self.gates.iter().any(|g| Self::edges(&z.poly, true).any(|(a, b)| segment_dist(g.at, a, b) <= 2.0 * CELL))) {
            Some("A zone has no gate, so nobody can get in. Press Ready again to start anyway.")
        } else {
            None
        }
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
        if let Some(i) = self.gate_near(at, 6.0) {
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
            Kind::Mortar => list + copies,
            Kind::Howitzer => list + 200 * copies,
            _ => list,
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

    fn goal_field(&mut self, dest: usize) -> Vec<u32> {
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
    fn reprice_zones(&mut self) {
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

    /// New secret outbreak places, each on a street where people are, well apart from each other.
    pub fn randomize_outbreaks(&mut self, seed: u64) {
        if self.civs.is_empty() {
            return;
        }
        let mut rng = Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        // Well inside the city: never near the edge of the stage.
        let square = [p(0.0, 0.0), p(self.map.w, 0.0), p(self.map.w, self.map.h), p(0.0, self.map.h)];
        let outline: Vec<P> = self.stage_poly().map_or(square.to_vec(), <[P]>::to_vec);
        let span = |v: fn(&P) -> f32| outline.iter().map(v).fold(f32::MIN, f32::max) - outline.iter().map(v).fold(f32::MAX, f32::min);
        let margin = self.tune.outbreak_edge_margin * span(|q| q.x).min(span(|q| q.y));
        let inland = |q: P| Self::edges(&outline, true).all(|(a, b)| segment_dist(q, a, b) >= margin);
        let mut spots: Vec<P> = if self.rules.has(Mutator::FromEdges) { self.edge_spots() } else { self.civs.iter().map(|c| c.pos).filter(|&q| inland(q)).collect() };
        if spots.is_empty() {
            spots = self.civs.iter().map(|c| c.pos).collect();
        }
        // A packed little stage is lost in seconds: one horde only, starting where few people are.
        let small = self.walkable_land < SMALL_STAGE;
        if small {
            let at: Vec<P> = self.civs.iter().map(|c| c.pos).collect();
            let mut quiet: Vec<(usize, P)> = (0..200)
                .map(|_| spots[(rng.f() * spots.len() as f32) as usize % spots.len()])
                .map(|q| (at.iter().filter(|c| c.dist(q) < 80.0).count(), q))
                .collect();
            quiet.sort_by_key(|s| s.0);
            spots = quiet.into_iter().take(40).map(|s| s.1).collect();
        }
        // More ground, more hordes, spread over it.
        let km2 = area(&outline) / 1e6;
        let count = ((km2 * self.tune.outbreaks_per_km2).round() as usize).clamp((self.tune.outbreaks_min as usize).max(1), 40);
        let count = if small { 1 } else { count };
        let spacing = (area(&outline) / count as f32).sqrt();
        let mut picks: Vec<P> = Vec::new();
        for i in 0..1000 {
            let q = spots[(rng.f() * spots.len() as f32) as usize % spots.len()];
            // The wanted spacing shrinks if the area is too small for it.
            if picks.iter().all(|o| o.dist(q) > spacing * (1.0 - i as f32 / 1000.0)) {
                picks.push(q);
                if picks.len() == count {
                    break;
                }
            }
        }
        self.outbreaks = picks;
    }

    /// Hordes never rise inside a safe zone or against its walls: move those somewhere else.
    fn clear_outbreaks(&mut self) {
        let clear = |g: &Game, q: P, gap: f32| {
            g.inside[g.cell(q)] == 0 && g.zones.iter().filter(|z| z.closed).all(|z| Self::edges(&z.poly, true).all(|(a, b)| segment_dist(q, a, b) >= gap))
        };
        let mut from: Vec<P> = if self.rules.has(Mutator::FromEdges) { self.edge_spots() } else { Vec::new() };
        if from.is_empty() {
            from = self.civs.iter().map(|c| c.pos).collect();
        }
        for i in 0..self.outbreaks.len() {
            if clear(self, self.outbreaks[i], OUTBREAK_GAP) {
                continue;
            }
            // Relax the distance only when the stage has no room for it.
            for gap in [OUTBREAK_GAP, OUTBREAK_GAP / 3.0, 0.0] {
                let spots: Vec<P> = from.iter().copied().filter(|&q| clear(self, q, gap)).collect();
                if spots.is_empty() {
                    continue;
                }
                // Of a few random spots, the one furthest from the other hordes.
                let apart = |q: P| self.outbreaks.iter().enumerate().filter(|o| o.0 != i).map(|o| o.1.dist(q)).fold(f32::MAX, f32::min);
                let picks: Vec<P> = (0..20).map(|_| spots[(self.rng.f() * spots.len() as f32) as usize % spots.len()]).collect();
                if let Some(best) = picks.into_iter().max_by(|&a, &b| apart(a).total_cmp(&apart(b))) {
                    self.outbreaks[i] = best;
                }
                break;
            }
        }
    }

    pub fn start(&mut self) {
        if self.phase != Phase::Planning || self.cash < 0 || self.rule_block().is_some() {
            return;
        }
        if self.has(Perk::WeakBridges) {
            self.bridges.iter_mut().for_each(|b| b.hp = b.hp.min(b.max_hp * 0.28));
        }
        self.phase = Phase::Battle;
        self.update_zones();
        let mut units = std::mem::take(&mut self.units);
        for u in &mut units {
            // Again, in case the control panel changed the table since placing.
            (u.ammo, u.reloads) = (magazine(&self.tune, u.kind, u.level), self.tune.weapons[u.kind as usize].outside);
            u.cooldown = if u.kind.on_roof() && !self.supplied(u.pos) { self.tune.outside_delay } else { 0.0 };
        }
        self.units = units;
        self.delay_ships();
        if let Some(h) = &self.horde {
            for (o, &spot) in self.outbreaks.iter_mut().zip(&h.spots) {
                *o = spot;
            }
        }
        self.clear_outbreaks();
        let full = (self.tune.outbreak_size as f32 * self.rules.horde()).round();
        let size = if self.stage == 1 { (full * FIRST_STAGE_HORDE).ceil() as u32 } else { full as u32 };
        // Against a player a handful is shot before it can be steered: a small stage's one horde is bigger.
        let floor = if self.horde.is_some() { horde::FEWEST_STARTING / self.outbreaks.len().max(1) as u32 } else { 0 };
        let size = size.max(floor);
        for o in self.outbreaks.clone() {
            let mut made = 0;
            // The search widens, so walling in a ring only pushes the outbreak outwards.
            for i in 0..20_000 {
                let big = self.horde.as_ref().is_some_and(|h| h.has(horde::ZPerk::BigStart));
                if made == size * if big { 3 } else { 2 } / 2 {
                    break;
                }
                let r = 25.0 + i as f32 / 20.0;
                let q = p(o.x + self.rng.range(-r, r), o.y + self.rng.range(-r, r));
                let c = self.cell(q);
                if self.walkable(c) && self.inside[c] == 0 {
                    self.spawn_zombie(q);
                    made += 1;
                }
            }
        }
    }

    fn rise(&mut self) {
        let mut up = Vec::new();
        let now = self.time + 1e-3;
        self.rising.retain(|&(due, q)| due > now || {
            up.push(q);
            false
        });
        up.into_iter().for_each(|q| self.spawn_zombie(q));
    }

    pub fn spawn_zombie(&mut self, pos: P) {
        let mut pos = self.clamp(pos);
        let c = self.cell(pos);
        if self.wall_hp[c] > 0.0 {
            // Bitten in a gateway: rise beside the wall, outside first, never inside it.
            let (x, y, w) = (c % self.gw, c / self.gw, self.gw);
            let near = (y.saturating_sub(4)..(y + 5).min(self.gh))
                .flat_map(|ny| (x.saturating_sub(4)..(x + 5).min(w)).map(move |nx| ny * w + nx))
                .filter(|&n| self.walkable(n))
                .min_by(|&a, &b| (self.inside[a] > 0).cmp(&(self.inside[b] > 0)).then(self.center(a).dist(pos).total_cmp(&self.center(b).dist(pos))));
            pos = near.map_or(pos, |n| self.center(n));
        }
        let roll = self.rng.f();
        let speed = self.speed_for(roll);
        let off = p(self.rng.range(-1.0, 1.0), self.rng.range(-1.0, 1.0));
        self.zombies.push(Zombie { kind: Mutant::Plain, roll, pos, speed, off, dir: p(0.0, 0.0), prey: pos, lock: 0.0, damage: 0.0, stun: 0.0, moved: false, rally: 0 });
    }

    fn speed_for(&self, roll: f32) -> f32 {
        self.tune.zombie_speed_min + (self.tune.zombie_speed_max - self.tune.zombie_speed_min) * roll
    }

    /// HP of a plain zombie right now; see `max_hp` for mutants.
    pub fn zombie_hp(&self) -> f32 {
        let t = &self.tune;
        let hp = (1.0 + ((self.time - t.zombie_hp_delay).max(0.0) / 60.0) * t.zombie_hp_per_minute).min(t.zombie_hp_max).max(1.0);
        if self.rules.has(Mutator::Tough) { (hp * 5.0).min(40.0) } else { hp }
    }

    pub fn max_hp(&self, z: &Zombie) -> f32 {
        let thick = self.horde.as_ref().is_some_and(|h| h.has(horde::ZPerk::ThickHide));
        self.zombie_hp() * self.hp_factor(z.kind) * if thick { 1.3 } else { 1.0 }
    }

    fn hp_factor(&self, kind: Mutant) -> f32 {
        match kind {
            Mutant::Plain | Mutant::Runner => 1.0,
            // 9x with the default multiplier of 3.
            Mutant::Giant => 3.0 * self.tune.mutant_hp_multiplier,
            _ => self.tune.mutant_hp_multiplier,
        }
    }

    /// Small-arms damage after a shield; snipers and blasts pierce it.
    fn vs_shield(&self, z: &Zombie, damage: f32) -> f32 {
        if z.kind == Mutant::Shielded {
            (damage - self.tune.shield_block).max(0.0)
        } else {
            damage
        }
    }

    /// Cut to one decimal, so a lost 3.95% never reads "4.0%".
    pub fn saved_percent(&self) -> f32 {
        let saved = self.civs.len() + (self.airlifted + self.riding()) as usize;
        (1000 * saved / self.initial_civs.max(1)) as f32 / 10.0
    }

    /// Sets off napalm drums at once and C4 once armed.
    pub fn detonate_c4(&mut self) -> Result<(), &'static str> {
        let armed = self.time >= self.tune.weapons[Kind::C4 as usize].reload;
        let mut any = false;
        for u in self.units.iter_mut().filter(|u| !u.dead && (u.kind == Kind::Napalm || u.kind == Kind::C4 && armed)) {
            if self.phase != Phase::Battle {
                break;
            }
            u.dead = true;
            any = true;
            let w = self.tune.weapons[u.kind as usize];
            let (effect, structure) = if u.kind == Kind::C4 { (Effect::Damage, 800.0) } else { (Effect::Fire(w.damage, w.lasts), 0.0) };
            self.blasts.push(Blast { at: u.pos, radius: w.radius, damage: w.damage, delay: 0.0, hits_safe_zones: false, heavy: structure > 0.0, structure, effect, unit: None, from: None });
        }
        let waiting = !armed && self.units.iter().any(|u| !u.dead && u.kind == Kind::C4);
        match any {
            true => Ok(()),
            false if waiting => Err("C4 arms 15 s after READY"),
            false => Err("No C4 or napalm placed"),
        }
    }

    /// Advance the battle by one fixed step of `DT` seconds.
    pub fn step(&mut self) {
        if self.phase != Phase::Battle {
            return;
        }
        self.time += DT;
        self.tick += 1;
        self.sweep_fields();
        self.recharge_step();
        if self.tick % 10 == 6 {
            self.update_zones();
        }
        if self.tick % 5 == 1 {
            self.index_people();
        }
        let speeds = (self.tune.zombie_speed_min, self.tune.zombie_speed_max);
        if speeds != self.speeds {
            self.speeds = speeds;
            for i in 0..self.zombies.len() {
                self.zombies[i].speed = self.speed_for(self.zombies[i].roll);
            }
        }
        self.update_swim();
        // Neighbours in the list share memory; without this a big horde spends its time on cache misses.
        if self.tick % 20 == 3 {
            let (w, gh) = (self.gw, self.gh);
            self.zombies.sort_by_cached_key(|z| (z.pos.y / CELL) as usize % gh * w + (z.pos.x / CELL) as usize);
        }
        self.index_zombies();
        self.move_civs();
        // Both mark whoever they move as stunned for this step, so `move_zombies` leaves them alone.
        self.run_swimmers();
        self.run_pits();
        self.move_zombies();
        self.run_explosive();
        self.index_zombies();
        self.run_specials();
        self.run_horde();
        self.run_cards();
        self.run_vehicles();
        self.fire_units();
        self.fire_officers();
        self.explode();
        self.run_hazards();
        self.bite();
        self.die_out();
        let before = self.zombies.len();
        let mut zombies = std::mem::take(&mut self.zombies);
        zombies.retain(|z| z.damage < self.max_hp(z));
        self.zombies = zombies;
        self.kills += (before - self.zombies.len()) as u32;
        self.officers.retain(|o| !o.dead);
        self.check_end();
    }

    fn update_zones(&mut self) {
        self.zones.iter_mut().for_each(|z| z.people = 0);
        for i in 0..self.civs.len() {
            let z = self.inside[self.cell(self.civs[i].pos)];
            if z > 0 {
                self.zones[z as usize - 1].people += 1;
            }
        }
    }

    fn index_zombies(&mut self) {
        self.zombies_at.fill(0);
        let bw = (self.map.w / BUCKET) as usize + 1;
        let bh = (self.map.h / BUCKET) as usize + 1;
        let bucket = |q: P| ((q.y / BUCKET) as usize).min(bh - 1) * bw + ((q.x / BUCKET) as usize).min(bw - 1);
        self.bucket_start.clear();
        self.bucket_start.resize(bw * bh + 1, 0);
        for z in &self.zombies {
            self.bucket_start[bucket(z.pos)] += 1;
        }
        let mut sum = 0;
        for s in &mut self.bucket_start {
            sum += *s;
            *s = sum;
        }
        self.bucket_items.resize(self.zombies.len(), 0);
        for (i, z) in self.zombies.iter().enumerate() {
            let b = bucket(z.pos);
            self.bucket_start[b] -= 1;
            self.bucket_items[self.bucket_start[b] as usize] = i as u32;
        }
        for i in 0..self.zombies.len() {
            let c = self.cell(self.zombies[i].pos);
            self.zombies_at[c] = self.zombies_at[c].saturating_add(1);
        }
    }

    /// The gun a shell in flight came from. Its flight lasts distance / shell speed.
    pub fn shell_origin(&self, b: &Blast) -> Option<P> {
        b.unit.and_then(|u| self.units.get(u)).map(|u| u.pos)
    }

    /// Behind the walls of a safe zone nobody has broken into.
    pub fn sheltered(&self, q: P) -> bool {
        let z = self.inside[self.cell(q)];
        z > 0 && !self.zones[z as usize - 1].breached
    }

    /// Whether a heavy strike here would hit (our walls, a roof with one of our guns).
    pub fn strike_risk(&self, at: P, radius: f32) -> (bool, bool) {
        let cell = |v: f32, n: usize| ((v / CELL).max(0.0) as usize).min(n - 1);
        let walls = (cell(at.y - radius, self.gh)..=cell(at.y + radius, self.gh))
            .flat_map(|y| (cell(at.x - radius, self.gw)..=cell(at.x + radius, self.gw)).map(move |x| y * self.gw + x))
            .any(|c| self.wall_hp[c] > 0.0 && self.center(c).dist(at) <= radius);
        let guns = self.units.iter().filter(|u| !u.dead).filter_map(|u| u.building).any(|i| {
            let house = &self.map.buildings[i];
            !self.fallen(i) && (house.center.dist(at) <= radius || point_in(&house.poly, at))
        });
        (walls, guns)
    }

    /// The one friendly-fire rule, for every area weapon: it kills people outside intact safe zones.
    pub fn blast_kills(&self, b: &Blast, q: P) -> bool {
        q.dist(b.at) <= b.radius && (b.hits_safe_zones || !self.sheltered(q) || self.ultra() && b.automatic())
    }

    /// Where an area weapon should fire: a thick crowd, preferably near a safe zone, with some luck
    /// so that guns do not all pick the same spot. Scored on the coarse zombie grid.
    fn area_target(&mut self, from: P, min: f32, max: f32, sight: bool) -> Option<P> {
        let bw = (self.map.w / BUCKET) as usize + 1;
        let mut best: Option<(f32, P)> = None;
        for b in 0..self.bucket_start.len().saturating_sub(1) {
            let (start, end) = (self.bucket_start[b] as usize, self.bucket_start[b + 1] as usize);
            if start == end {
                continue;
            }
            let at = p(((b % bw) as f32 + 0.5) * BUCKET, ((b / bw) as f32 + 0.5) * BUCKET);
            let d = at.dist(from);
            if d < min || d > max {
                continue;
            }
            let to_zone = self
                .zones
                .iter()
                .filter(|z| z.closed && !z.breached)
                .flat_map(|z| Self::edges(&z.poly, true))
                .map(|(a, c)| segment_dist(at, a, c))
                .fold(f32::MAX, f32::min);
            let near = (1.0 - to_zone / 100.0).max(0.0);
            let luck = self.rng.f() * self.tune.target_randomness;
            let score = (end - start) as f32 * (1.0 + self.tune.target_zone_weight * near) * (1.0 + luck);
            if best.map_or(true, |(s, _)| score > s) {
                // One of the bucket's zombies, from a random start; a tank needs to see it.
                let first = (self.rng.f() * (end - start) as f32) as usize;
                let seen = (0..end - start).map(|i| self.zombies[self.bucket_items[start + (first + i) % (end - start)] as usize].pos).find(|&z| (min..=max).contains(&z.dist(from)) && (!sight || self.line_of_sight(from, z, None)));
                if let Some(z) = seen {
                    best = Some((score, z));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Live zombies within `radius` of `at`.
    fn zombies_near(&self, at: P, radius: f32, mut f: impl FnMut(usize, f32) -> bool) {
        let bw = (self.map.w / BUCKET) as usize + 1;
        let bh = (self.map.h / BUCKET) as usize + 1;
        let (x0, x1) = (((at.x - radius).max(0.0) / BUCKET) as usize, (((at.x + radius) / BUCKET) as usize).min(bw - 1));
        let (y0, y1) = (((at.y - radius).max(0.0) / BUCKET) as usize, (((at.y + radius) / BUCKET) as usize).min(bh - 1));
        let hp = self.zombie_hp();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let b = y * bw + x;
                for &i in &self.bucket_items[self.bucket_start[b] as usize..self.bucket_start[b + 1] as usize] {
                    let z = &self.zombies[i as usize];
                    let d = z.pos.dist(at);
                    let hp = hp * self.hp_factor(z.kind);
                    if d <= radius && z.damage < hp && !f(i as usize, d) {
                        return;
                    }
                }
            }
        }
    }

    /// Step from `pos` towards `target` (at most `dist` metres), staying on cells allowed by `pass`.
    fn advance(&self, pos: P, target: P, dist: f32, pass: impl Fn(usize, usize) -> bool) -> P {
        let from = self.cell(pos);
        let try_to = |t: P| -> Option<P> {
            let d = pos.dist(t);
            if d < 0.01 {
                return None;
            }
            let k = (dist / d).min(1.0);
            let q = p(pos.x + (t.x - pos.x) * k, pos.y + (t.y - pos.y) * k);
            let c = self.cell(q);
            (c == from || pass(from, c)).then_some(q)
        };
        try_to(target).or_else(|| try_to(self.center(from))).unwrap_or(pos)
    }

    /// Neighbour with the lowest field value (or highest, for fleeing).
    fn downhill(&self, c: usize, field: &[u32], uphill: bool, pass: impl Fn(usize, usize) -> bool) -> Option<usize> {
        let mut best = None;
        let mut best_v = field[c];
        self.neighbors(c, pass, |n| {
            let v = field[n];
            if if uphill { v > best_v } else { v < best_v } {
                best_v = v;
                best = Some(n);
            }
        });
        best
    }

    fn move_civs(&mut self) {
        let mut civs = std::mem::take(&mut self.civs);
        for (i, civ) in civs.iter_mut().enumerate() {
            let i = i as u64;
            let c = self.cell(civ.pos);
            if self.gassed(civ.pos) {
                continue;
            }
            if let Some(q) = self.horde.as_ref().and_then(|h| h.pulled(civ.pos, i)) {
                civ.goal = 0;
                civ.pos = self.advance(civ.pos, q, self.tune.civ_calm_speed * 2.0 * DT, |a, b| self.civ_step(a, b));
                continue;
            }
            let sheltered = self.inside[c] > 0 && !self.zones[self.inside[c] as usize - 1].breached;
            // Looking around is staggered: each one checks every eighth step (0.4 s).
            if (self.tick + i) % 8 == 0 {
                if self.scare(civ.pos).is_some() {
                    // A moment of shock the first time (panic above 4 means not moving yet).
                    let shock = if civ.panic == 0.0 { civ.off.x.abs() * self.tune.civ_reaction } else { 0.0 };
                    civ.panic = civ.panic.max(4.0 + shock);
                } else if civ.panic == 0.0 {
                    // While calm, `dir` is the way away from danger sensed further off, or nothing.
                    civ.dir = if sheltered { p(0.0, 0.0) } else { self.wary(civ.pos) };
                }
            }
            civ.panic = (civ.panic - DT).max(0.0);
            // Their zone is broken into: they make for another, not all at once, and a few the wrong way.
            let broken = self.inside[c] > 0 && !sheltered && self.to_gate[c] != UNREACHED;
            if broken && (self.tick + i) % 20 == 0 && nav::noise(i, self.tick / 20) < 0.35 {
                civ.goal = EVACUATING;
            }
            if civ.goal == EVACUATING {
                if sheltered || self.to_gate[c] == UNREACHED {
                    civ.goal = 0;
                } else {
                    civ.panic = civ.panic.max(4.0);
                }
            }
            let panicked = civ.panic > 0.0;
            let step = |a: usize, b: usize| self.civ_step(a, b);
            let mut target = None;
            // Some are quicker than others: with the default speeds about one in eight can outrun a slow zombie.
            let mut speed = if panicked { self.tune.civ_panic_speed * (0.85 + 0.26 * civ.off.y.abs()) } else { self.tune.civ_calm_speed };
            if broken && panicked && nav::noise(i ^ 0x77, self.tick / 60) < 0.08 {
                self.flee(civ, i, speed);
                continue;
            }
            if self.gate[c] && !self.zones[self.wall_zone[c] as usize].breached {
                // In the gateway: step through to the nearest ground inside. On a slanted wall the middle
                // of a gate has no inside neighbour, so people walking cell by cell stuck there.
                if let Some(q) = self.just_inside(c) {
                    civ.pos = q;
                }
                continue;
            } else if !sheltered && self.to_gate[c] != UNREACHED && self.coverage_by(Ability::Broadcast, civ.pos) > 0 {
                target = self.downhill(c, &self.to_gate, false, step);
                speed = 23.4;
            } else if !sheltered && self.to_gate[c] != UNREACHED && panicked {
                let next = self.downhill(c, &self.to_gate, false, step);
                // Do not run towards the zombies to reach a gate.
                let threat = if next.is_some() && civ.goal != TO_GATE { self.scare(civ.pos) } else { None };
                target = next.filter(|&n| {
                    threat.map_or(true, |z| {
                        let q = self.center(n);
                        (q.x - civ.pos.x) * (z.x - civ.pos.x) + (q.y - civ.pos.y) * (z.y - civ.pos.y) <= 0.0
                    })
                });
            }
            if target.is_none() && panicked {
                if civ.panic <= 4.0 && self.flee(civ, i, speed) && !sheltered && self.to_gate[c] != UNREACHED && civ.goal != EVACUATING {
                    civ.goal = TO_GATE;
                }
                continue;
            }
            if panicked {
                // Panic breaks the formation.
                if civ.goal != EVACUATING && (civ.goal != TO_GATE || sheltered) {
                    civ.goal = 0;
                }
            } else if target.is_none() {
                if civ.goal == TO_GATE {
                    civ.goal = 0;
                }
                target = self.ordered(civ, c, sheltered);
                match target {
                    Some(_) if self.goals.get((civ.goal as usize).wrapping_sub(1)).is_some_and(|g| g.order == Order::Corridor) => speed = self.tune.civ_panic_speed,
                    Some(_) => {}
                    None if self.goals.iter().any(|g| g.order == Order::Hold && civ.pos.dist(g.from) <= g.radius) => continue,
                    // A gate close by is worth walking to; everyone else just strolls.
                    None if !sheltered && self.to_gate[c] <= steps(60.0) => {
                        // Not if that leads towards the danger.
                        target = self.downhill(c, &self.to_gate, false, step).filter(|&n| (self.center(n).x - civ.pos.x) * civ.dir.x + (self.center(n).y - civ.pos.y) * civ.dir.y >= 0.0);
                    }
                    None => {}
                }
                if target.is_none() {
                    // Newcomers move off into the zone, each to their own depth, so the gate stays free.
                    if sheltered && self.from_gate[c] < steps(6.0 + 48.0 * civ.off.x.abs()) {
                        self.settle(civ, i, c, speed);
                        continue;
                    }
                    let next = self.clamp(p(civ.pos.x + civ.dir.x * speed * DT, civ.pos.y + civ.dir.y * speed * DT));
                    let n = self.cell(next);
                    if !sheltered && (civ.dir.x != 0.0 || civ.dir.y != 0.0) && (n == c || self.civ_step(c, n)) {
                        civ.pos = next;
                    } else {
                        self.wander(civ, i, speed * 0.7);
                    }
                    continue;
                }
            }
            if let Some(n) = target {
                let mut t = self.center(n);
                t.x += civ.off.x;
                t.y += civ.off.y;
                civ.pos = self.advance(civ.pos, t, speed * DT, step);
            }
        }
        self.civs = civs;
    }

    /// A step deeper into the zone, in whatever direction that does it.
    fn settle(&self, civ: &mut Civ, i: u64, c: usize, speed: f32) {
        let first = nav::noise(i, self.tick / 40) * std::f32::consts::TAU;
        for k in 0..8 {
            // Turn by 135 degrees each time, which tries all eight headings.
            let a = first + k as f32 * std::f32::consts::TAU * 0.375;
            let (dx, dy) = (a.cos(), a.sin());
            let probe = self.cell(p(civ.pos.x + dx * CELL, civ.pos.y + dy * CELL));
            let next = p(civ.pos.x + dx * speed * DT, civ.pos.y + dy * speed * DT);
            let n = self.cell(next);
            if self.walkable(probe) && self.from_gate[probe] > self.from_gate[c] && (n == c || self.walkable(n)) {
                civ.pos = next;
                return;
            }
        }
        self.wander(civ, i, speed);
    }

    /// The closest open spot inside the zone whose gate is cell `c`.
    fn just_inside(&self, c: usize) -> Option<P> {
        let (x, y) = ((c % self.gw) as isize, (c / self.gw) as isize);
        let zone = self.wall_zone[c] + 1;
        let mut best: Option<(isize, usize)> = None;
        for dy in -4..=4 {
            for dx in -4..=4 {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx as usize >= self.gw || ny as usize >= self.gh {
                    continue;
                }
                let n = ny as usize * self.gw + nx as usize;
                if self.inside[n] == zone && !self.gate[n] && self.walkable(n) && best.map_or(true, |b| dx * dx + dy * dy < b.0) {
                    best = Some((dx * dx + dy * dy, n));
                }
            }
        }
        best.map(|b| self.center(b.1))
    }

    /// The next cell for a calm person under a corridor or hold order. Once in, they stay with it until
    /// they get there or panic, even where the streets lead outside the drawn strip.
    fn ordered(&self, civ: &mut Civ, c: usize, sheltered: bool) -> Option<usize> {
        // Orders never take people back out of a zone.
        // A corridor is over once you are in: kept up, it pulls arrivals back into a ring around its end.
        let may = |g: &Goal| !sheltered || g.order == Order::Hold && self.inside[self.cell(g.to)] == self.inside[c];
        let arrived = |g: &Goal, q: P| match g.order {
            Order::Corridor => q.dist(g.to) <= 6.0,
            Order::Hold => q.dist(g.from) <= g.radius,
        };
        if civ.goal == 0 {
            let takes = |g: &Goal| {
                may(g)
                    && !arrived(g, civ.pos)
                    && match g.order {
                        Order::Corridor => segment_dist(civ.pos, g.from, g.to) <= g.radius,
                        Order::Hold => civ.pos.dist(g.from) <= g.radius * 4.0,
                    }
            };
            // Corridors beat holds, and the newest order beats older ones.
            let newest = |order| self.goals.iter().rposition(|g| g.order == order && takes(g));
            civ.goal = newest(Order::Corridor).or_else(|| newest(Order::Hold)).map_or(civ.goal, |i| i as u16 + 1);
        }
        let g = self.goals.get((civ.goal as usize).wrapping_sub(1))?;
        let next = self.downhill(c, &g.field, false, |a, b| self.civ_step(a, b));
        if next.is_none() || !may(g) || arrived(g, civ.pos) {
            civ.goal = 0;
            return None;
        }
        next
    }

    /// Damage one biter does to a wall in a step.
    fn wall_bite(&self) -> f32 {
        let gnaw = self.horde.as_ref().is_some_and(|h| h.has(horde::ZPerk::Gnaw));
        self.tune.bite_wall_dps * DT * if gnaw { 1.75 } else { 1.0 }
    }

    fn move_zombies(&mut self) {
        let mut zombies = std::mem::take(&mut self.zombies);
        let mut broke = false;
        let mut biters = std::collections::BTreeMap::<usize, u8>::new();
        // Speed for those free to walk this step, NaN for the rest.
        let mut walk = vec![f32::NAN; zombies.len()];
        for (z, walk) in zombies.iter_mut().zip(&mut walk) {
            // Their own for life: it decides lane, temper and sway, and deaths shuffle positions in the list.
            let seed = z.roll.to_bits() as u64;
            if std::mem::take(&mut z.moved) {
                continue;
            }
            if z.stun > 0.0 {
                z.stun -= DT;
                continue;
            }
            if (self.tick + seed) % 10 == 0 {
                self.sense(z, seed);
            }
            let c = self.cell(z.pos);
            let frenzy = self.horde.as_ref().map_or(1.0, |h| h.frenzy(z.pos));
            let own = if z.kind == Mutant::Runner { 1.6 } else { 1.0 };
            let speed = z.speed * own * frenzy * if self.spikes[c] { 0.4 } else { 1.0 };
            let ordered = self.horde.as_ref().and_then(|h| h.rallies.get((z.rally as usize).wrapping_sub(1))?.as_ref());
            let field = ordered.map_or(&self.prey, |r| &r.field);
            // A standing wall or gate on the shortest way to the closest person gets chewed.
            if z.lock <= 0.0 {
                if let Some(n) = self.in_the_way(c, field, |b| self.open_terrain(b)) {
                    let count = biters.entry(n).or_insert(0);
                    if *count < 4 {
                        *count += 1;
                        self.wall_hp[n] -= self.wall_bite();
                        if self.wall_hp[n] <= 0.0 {
                            self.breach(n);
                            broke = true;
                        }
                    }
                    // Those who cannot get a bite in wait their turn.
                    continue;
                }
            }
            // Nobody to reach: shamble slowly instead of sprinting off.
            *walk = if field[c] != UNREACHED { speed } else { speed * 0.1 };
        }
        self.walk_all(&mut zombies, &walk);
        self.zombies = zombies;
        self.attacked = biters.into_keys().collect();
        if broke {
            self.walls_changed();
        }
    }

    // ---------------------------------------------------------------- mutations

    fn open_pit(&mut self) {
        if self.pits.len() >= 4 || self.zombies.is_empty() {
            return;
        }
        let mut best: Option<(usize, P)> = None;
        for _ in 0..30 {
            let q = self.zombies[(self.rng.f() * self.zombies.len() as f32) as usize % self.zombies.len()].pos;
            let clear = self.walkable(self.cell(q))
                && self.pits.iter().all(|o| o.pos.dist(q) > 2.0 * PIT_RADIUS)
                && self.zones.iter().all(|z| Self::edges(&z.poly, z.closed).all(|(a, b)| segment_dist(q, a, b) >= 80.0));
            if clear {
                let mut n = 0;
                self.zombies_near(q, PIT_RADIUS, |_, _| {
                    n += 1;
                    true
                });
                if best.map_or(true, |b| n > b.0) {
                    best = Some((n, q));
                }
            }
        }
        if let Some((_, pos)) = best {
            self.pits.push(Pit { pos, left: PIT_TIME });
        }
    }

    fn run_pits(&mut self) {
        if self.tune.mosh_interval > 0.0 && self.stage >= self.tune.mosh_from_stage as usize {
            self.pit_timer += DT;
            if self.pit_timer >= self.tune.mosh_interval {
                self.pit_timer = 0.0;
                self.open_pit();
            }
        }
        let mut pits = std::mem::take(&mut self.pits);
        // Zombies that merged into a giant, removed once every pit is done with the indices.
        let mut merged = Vec::new();
        pits.retain_mut(|pit| {
            let mut caught = Vec::new();
            self.zombies_near(pit.pos, PIT_RADIUS, |i, _| {
                if self.zombies[i].kind == Mutant::Plain {
                    caught.push(i);
                }
                caught.len() < PIT_PULL
            });
            pit.left -= DT;
            let done = pit.left <= DT * 0.5;
            if done {
                // The share of the trapped that goes into giants, ten bodies each.
                let n = caught.len();
                let giants = ((n as f32 * self.tune.giant_share.clamp(0.0, 1.0) / 10.0).round() as usize).min(n / 10);
                for ten in caught.drain(..giants * 10).collect::<Vec<_>>().chunks(10) {
                    self.zombies[ten[0]].kind = Mutant::Giant;
                    merged.extend_from_slice(&ten[1..]);
                }
            }
            for i in caught {
                let z = self.zombies[i];
                if done {
                    self.zombies[i].kind = self.mutation();
                } else if !z.moved && z.stun <= 0.0 && self.walkable(self.cell(z.pos)) {
                    let ring = p(pit.pos.x + z.off.x * 8.0, pit.pos.y + z.off.y * 8.0);
                    self.zombies[i].pos = self.advance(z.pos, ring, 20.0 * DT, |_, b| self.walkable(b));
                    self.zombies[i].moved = true;
                }
            }
            !done
        });
        self.pits = pits;
        if !merged.is_empty() {
            merged.sort_unstable_by(|a, b| b.cmp(a));
            merged.dedup();
            for i in merged {
                self.zombies.swap_remove(i);
            }
            self.index_zombies();
        }
    }

    /// Shares are fractions; whatever is left under 1 stays plain.
    fn mutation(&mut self) -> Mutant {
        let t = &self.tune;
        let shares = [(Mutant::Explosive, t.explosive_share), (Mutant::Shielded, t.shielded_share), (Mutant::Swimmer, t.swimmer_share * if self.rules.has(Mutator::Swimmers) { 3.0 } else { 1.0 })];
        let mut roll = self.rng.f() * shares.iter().map(|s| s.1.max(0.0)).sum::<f32>().max(1.0);
        for (kind, share) in shares {
            if roll < share.max(0.0) {
                return kind;
            }
            roll -= share.max(0.0);
        }
        Mutant::Plain
    }

    fn swim_pass(&self, c: usize) -> bool {
        self.swim_open(c) && self.wall_hp[c] <= 0.0
    }

    /// Land or water, whether or not a wall stands there.
    fn swim_open(&self, c: usize) -> bool {
        self.open_terrain(c) || self.play[c] && self.terrain[c] == Terrain::Water
    }

    /// Swimmers take over from normal movement while in water or when water is the shorter way.
    fn run_swimmers(&mut self) {
        let mut broke = false;
        let mut biters = std::collections::BTreeMap::<usize, u8>::new();
        for i in 0..self.zombies.len() {
            let z = self.zombies[i];
            if z.kind != Mutant::Swimmer || z.moved || z.stun > 0.0 {
                continue;
            }
            let c = self.cell(z.pos);
            if self.terrain[c] != Terrain::Water && self.swim[c] >= self.prey[c] {
                continue;
            }
            // Walls in the water, or on the shore, get chewed like any other.
            if let Some(n) = self.in_the_way(c, &self.swim, |b| self.swim_open(b)) {
                self.zombies[i].moved = true;
                let count = biters.entry(n).or_insert(0);
                if *count < 4 {
                    *count += 1;
                    self.wall_hp[n] -= self.wall_bite();
                    if self.wall_hp[n] <= 0.0 {
                        self.breach(n);
                        broke = true;
                    }
                }
                continue;
            }
            if let Some(n) = self.downhill(c, &self.swim, false, |_, b| self.swim_pass(b)) {
                let t = self.center(n);
                self.zombies[i].pos = self.advance(z.pos, p(t.x + z.off.x, t.y + z.off.y), z.speed * DT, |_, b| self.swim_pass(b));
                self.zombies[i].moved = true;
            }
        }
        if broke {
            self.walls_changed();
        }
    }

    /// Explosive mutants go off on touching a wall: 10% of its full HP to every wall cell within 9 m.
    fn run_explosive(&mut self) {
        let mut broke = false;
        let mut i = 0;
        while i < self.zombies.len() {
            let z = self.zombies[i];
            if z.kind != Mutant::Explosive || self.gate_cells(z.pos).is_empty() {
                i += 1;
                continue;
            }
            self.zombies.swap_remove(i);
            self.fx.push(Fx::Boom(z.pos, 9.0));
            let c = self.cell(z.pos);
            let (x, y) = (c % self.gw, c / self.gw);
            for ny in y.saturating_sub(3)..(y + 4).min(self.gh) {
                for nx in x.saturating_sub(3)..(x + 4).min(self.gw) {
                    let n = ny * self.gw + nx;
                    if self.wall_hp[n] > 0.0 && self.center(n).dist(z.pos) <= 9.0 {
                        self.wall_hp[n] -= 0.1 * self.full_hp(n);
                        if self.wall_hp[n] <= 0.0 {
                            self.breach(n);
                            broke = true;
                        }
                    }
                }
            }
        }
        if broke {
            self.walls_changed();
        }
    }

    fn breach(&mut self, c: usize) {
        let at = self.center(c);
        self.breaches.push(at);
        self.wall_hp[c] = 0.0;
        self.gate[c] = false;
        for z in [self.wall_zone[c], self.wall_zone2[c]] {
            if let Some(z) = self.zones.get_mut(z as usize) {
                z.breached = true;
            }
        }
    }

    /// Does the ground leave `b` visible from `a`, `own` being the roof the gun stands on? Buildings never block.
    pub fn line_of_sight(&self, a: P, b: P, own: Option<usize>) -> bool {
        if self.map.elev.h.is_empty() {
            return true;
        }
        let eye = self.map.ground(a) + own.map_or(0.0, |o| self.map.buildings[o].height) + 1.5;
        let target = self.map.ground(b) + 1.5;
        // The elevation grid is about 10 m, so sampling twice that far apart is enough for moving guns.
        let steps = (a.dist(b) / 20.0).ceil() as usize;
        (1..steps).all(|i| {
            let t = i as f32 / steps as f32;
            self.map.ground(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)) < eye + (target - eye) * t
        })
    }

    /// What a fixed gun sees, worked out once per place.
    pub fn sight(&self, at: P, own: Option<usize>) -> Arc<Sight> {
        let key = [at.x.to_bits(), at.y.to_bits(), own.map_or(0, |o| o as u32 + 1)];
        self.sights.0.lock().unwrap().entry(key).or_insert_with(|| Arc::new(Sight::new(&self.map, at, own))).clone()
    }

    /// Is the flat line from a roof gun to `b` free of buildings? Only the rail bolt cares.
    pub fn bolt_clear(&self, a: P, b: P, own: Option<usize>) -> bool {
        const STEP: f32 = CELL * 0.5;
        let own = own.map_or(0, |b| b as u32 + 1);
        let n = (a.dist(b) / STEP) as usize;
        (1..=n).all(|i| {
            let t = i as f32 * STEP / a.dist(b);
            let c = self.cell(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
            self.terrain[c] != Terrain::Building || self.building_at[c] == own
        })
    }

    /// Turn a cone weapon. A sniper turned in battle holds fire while its cone swings round.
    pub fn aim(&mut self, i: usize, angle: f32) {
        let battle = self.phase == Phase::Battle;
        if let Some(u) = self.units.get_mut(i).filter(|u| u.aim != angle) {
            u.aim = angle;
            if battle && u.kind == Kind::Sniper {
                u.cooldown = u.cooldown.max(REAIM_BLACKOUT);
            }
        }
    }

    /// Nearest zombie in the ring [min, max] (and cone) that can be seen.
    fn find_target(&self, u: &Unit, min: f32, max: f32, cone: Option<f32>, need_sight: bool) -> Option<usize> {
        // Guns on roofs never move, so their view is kept; vehicles look as they go.
        let sight = (need_sight && u.building.is_some()).then(|| self.sight(u.pos, u.building));
        // Search close first so dense hordes do not cost a full-range scan.
        // Snipers look over their whole cone at once: any mutant beats a nearer plain zombie.
        let sniper = u.kind == Kind::Sniper;
        let mut r = if sniper { max } else { (min + 40.0).min(max) };
        loop {
            let mut found: [(f32, usize); 8] = [(f32::MAX, usize::MAX); 8];
            self.zombies_near(u.pos, r, |i, d| {
                let z = self.zombies[i].pos;
                let key = if sniper && self.zombies[i].kind == Mutant::Plain { d + 1e7 } else { d };
                if d >= min && key < found[7].0 && cone.map_or(true, |half| angle_between((z.y - u.pos.y).atan2(z.x - u.pos.x), u.aim) <= half)
                    // Checked here, or eight zombies behind a house would hide the one in the street.
                    && (u.kind != Kind::Railgun || self.bolt_clear(u.pos, z, u.building))
                {
                    found[7] = (key, i);
                    found.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                }
                true
            });
            for &(_, i) in found.iter().filter(|f| f.1 != usize::MAX) {
                let z = self.zombies[i].pos;
                if !need_sight || sight.as_ref().map_or_else(|| self.line_of_sight(u.pos, z, None), |s| s.sees(z)) {
                    return Some(i);
                }
            }
            if r >= max {
                return None;
            }
            r = (r * 2.0).min(max);
        }
    }

    fn fire_units(&mut self) {
        let mut units = std::mem::take(&mut self.units);
        for (ui, u) in units.iter_mut().enumerate() {
            if u.dead {
                continue;
            }
            let w = self.tune.weapons[u.kind as usize];
            if let Some(f) = u.fuse.as_mut() {
                *f -= DT;
                if *f <= 0.0 {
                    u.dead = true;
                    let effect = match u.kind {
                        Kind::ChemMine => Effect::Gas(w.lasts),
                        Kind::Oil => Effect::Fire(w.damage, w.lasts),
                        _ => Effect::Damage,
                    };
                    self.blasts.push(Blast { at: u.pos, radius: w.radius, damage: w.damage, delay: 0.0, hits_safe_zones: false, heavy: false, structure: 0.0, effect, unit: Some(ui), from: None });
                }
                continue;
            }
            u.cooldown -= DT;
            if u.cooldown > 0.0 || self.horde.as_ref().is_some_and(|h| h.jammed(u.pos)) {
                continue;
            }
            if u.ammo == 0 {
                let supplied = self.supplied(u.pos);
                if u.kind == Kind::Turret || !supplied && u.reloads == 0 {
                    continue;
                }
                if !supplied {
                    u.reloads -= 1;
                }
                u.ammo = magazine(&self.tune, u.kind, u.level);
                u.cooldown = w.reload / self.bonus(Ability::Supply, u.pos, 0.3, 0.15);
                continue;
            }
            let speed = if self.roof_has(u.building, Ability::Speed) { 1.6 } else { 1.0 };
            let haste = speed * self.bonus(Ability::CommandPost, u.pos, 0.25, 0.125) * self.rallied(u.pos);
            let (min, max) = self.reach(u).unwrap_or((0.0, 0.0));
            let max = max * self.bonus(Ability::RadioTower, u.pos, 0.5, 0.25);
            let rate = (w.rate * haste).max(1e-3);
            match u.kind {
                Kind::Garrison | Kind::Turret | Kind::Sniper => {
                    // Fire rates above the tick rate shoot several times per step; the remainder carries over.
                    let shots = (((DT - u.cooldown) * rate) as u32).max(1).min(u.ammo);
                    u.cooldown += shots as f32 / rate;
                    for _ in 0..shots {
                        let Some(t) = self.find_target(u, min, max, u.kind.cone(), true) else {
                            u.cooldown = 0.25;
                            break;
                        };
                        let z = self.zombies[t];
                        let hp = self.max_hp(&z);
                        let damage = if u.kind == Kind::Sniper { w.damage } else { self.vs_shield(&z, w.damage) };
                        let z = &mut self.zombies[t];
                        z.damage += damage;
                        u.ammo -= 1;
                        if z.damage >= hp {
                            u.kills += 1;
                        }
                        let to = z.pos;
                        if u.kind.cone().is_none() {
                            u.aim = (to.y - u.pos.y).atan2(to.x - u.pos.x);
                        }
                        self.fx.push(Fx::Shot(u.pos, to));
                    }
                }
                Kind::Railgun => match self.find_target(u, min, max, u.kind.cone(), true) {
                    Some(t) => {
                        u.kills += self.pierce(u, self.zombies[t].pos, max, w.damage);
                        u.cooldown = 1.0 / rate;
                        u.ammo -= 1;
                    }
                    None => u.cooldown = 0.25,
                },
                Kind::Mortar | Kind::FireMortar | Kind::GasMortar | Kind::Howitzer | Kind::Mlrs => match self.area_target(u.pos, min, max, false) {
                    Some(target) => {
                        u.aim = (target.y - u.pos.y).atan2(target.x - u.pos.x);
                        let damage = hit_damage(&self.tune, u.kind, u.level);
                        let effect = match u.kind {
                            Kind::FireMortar => Effect::Fire(damage, w.lasts),
                            Kind::GasMortar => Effect::Gas(w.lasts),
                            _ => Effect::Damage,
                        };
                        self.fx.push(Fx::Launch(u.pos));
                        // The rocket launcher empties itself in one salvo.
                        let salvo = if u.kind == Kind::Mlrs { u.ammo } else { 1 };
                        let structure = if u.kind == Kind::Howitzer { damage } else { 0.0 };
                        for i in 0..salvo {
                            let mut at = target;
                            if u.kind == Kind::Mlrs {
                                let (a, r) = (self.rng.range(0.0, std::f32::consts::TAU), 18.0 * self.rng.f().sqrt());
                                at = p(at.x + a.cos() * r, at.y + a.sin() * r);
                            }
                            let flight = if u.kind == Kind::Howitzer { 4.0 } else { at.dist(u.pos) / self.tune.mortar_shell_speed.max(1.0) };
                            let delay = flight + i as f32 / rate;
                            self.blasts.push(Blast { at, radius: w.radius, damage, delay, hits_safe_zones: false, heavy: structure > 0.0, structure, effect, unit: Some(ui), from: None });
                        }
                        u.cooldown = if u.kind == Kind::Mlrs { salvo as f32 / rate } else { 1.0 / rate };
                        u.ammo -= salvo;
                    }
                    None => u.cooldown = 0.5,
                },
                Kind::Mine | Kind::ChemMine => {
                    let mut near = false;
                    self.zombies_near(u.pos, w.range, |_, _| {
                        near = true;
                        false
                    });
                    if near {
                        u.fuse = Some(w.reload);
                    }
                }
                Kind::Spikes | Kind::C4 | Kind::Napalm | Kind::Oil => u.cooldown = 1e9,
            }
        }
        self.units = units;
    }

    /// The rail bolt: hurts every zombie on the line through `target` until a safe zone wall (not the
    /// one of the zone the gun stands in), rising ground, the map edge or `range`.
    fn pierce(&mut self, u: &Unit, target: P, range: f32, damage: f32) -> u32 {
        const STEP: f32 = CELL * 0.5;
        let d = u.pos.dist(target).max(0.1);
        let at = |l: f32| p(u.pos.x + (target.x - u.pos.x) * l / d, u.pos.y + (target.y - u.pos.y) * l / d);
        let own = (self.inside[self.cell(u.pos)] as usize).checked_sub(1);
        let sight = self.sight(u.pos, u.building);
        let mut len = 0.0;
        while len + STEP <= range {
            let q = at(len + STEP);
            if q.x < 0.0 || q.y < 0.0 || q.x >= self.map.w || q.y >= self.map.h {
                break;
            }
            let c = self.cell(q);
            let zone = self.wall_zone[c] as usize;
            let house = self.terrain[c] == Terrain::Building && self.building_at[c] != u.building.map_or(0, |b| b as u32 + 1);
            if self.wall_hp[c] > 0.0 && self.zones[zone].closed && own != Some(zone) || house || !sight.sees(q) {
                break;
            }
            len += STEP;
        }
        let end = at(len);
        let mut hit = Vec::new();
        self.zombies_near(at(len * 0.5), len * 0.5 + 2.0, |i, _| {
            if segment_dist(self.zombies[i].pos, u.pos, end) <= 2.0 {
                hit.push(i);
            }
            true
        });
        let mut kills = 0;
        for i in hit {
            let z = self.zombies[i];
            self.zombies[i].damage += self.vs_shield(&z, damage);
            kills += (self.zombies[i].damage >= self.max_hp(&z)) as u32;
        }
        self.fx.push(Fx::Shot(u.pos, end));
        kills
    }

    /// Inside an intact safe zone with someone living in it.
    pub fn supplied(&self, at: P) -> bool {
        let z = self.inside[self.cell(at)] as usize;
        z > 0 && !self.zones[z - 1].breached && self.zones[z - 1].people > 0
    }

    /// (nearest, farthest) reach of a gun before Radio Tower bonuses; None for traps.
    pub fn reach(&self, u: &Unit) -> Option<(f32, f32)> {
        if !u.kind.on_roof() {
            return None;
        }
        let w = &self.tune.weapons[u.kind as usize];
        let b = u.building.map(|b| &self.map.buildings[b]);
        let (area, height) = b.map_or((0.0, 0.0), |b| (b.area, b.height));
        let (min, max) = match u.kind {
            Kind::Garrison => (0.0, (30.0 + 2.625 * area.sqrt()).min(w.range)),
            // Height reaches further, and widens the blind spot.
            Kind::Sniper => (w.min_range + height.min(450.0), (w.range + 4.7 * height.min(450.0)) * [1.0, 1.73, 2.45, 3.46][u.level]),
            Kind::Mortar | Kind::FireMortar | Kind::GasMortar | Kind::Mlrs => (w.min_range, w.range + 2.0 * height.min(150.0)),
            _ => (w.min_range, w.range),
        };
        let boost = if self.roof_has(u.building, Ability::Range) { 1.4 } else { 1.0 };
        Some((min, max * boost))
    }

    fn run_hazards(&mut self) {
        for i in 0..self.zombies.len() {
            let at = self.zombies[i].pos;
            if self.gassed(at) {
                self.zombies[i].stun = self.zombies[i].stun.max(0.5);
            }
        }
        // Damage twice a second.
        if self.tick % 10 == 0 && !self.hazards.is_empty() {
            let mut hazards = std::mem::take(&mut self.hazards);
            if self.has(Perk::FlammableGas) {
                let fires: Vec<(P, f32, f32)> = hazards.iter().filter_map(|h| if let Effect::Fire(dps, _) = h.effect { Some((h.at, h.radius, dps)) } else { None }).collect();
                for h in hazards.iter_mut().filter(|h| matches!(h.effect, Effect::Gas(_))) {
                    if let Some(&(_, _, dps)) = fires.iter().find(|f| f.0.dist(h.at) <= f.1 + h.radius) {
                        (h.effect, h.left) = (Effect::Fire(dps, 8.0), 8.0);
                    }
                }
            }
            let fire = |at: P, radius: f32| Blast { at, radius, damage: 0.0, delay: 0.0, hits_safe_zones: false, heavy: false, structure: 0.0, effect: Effect::Damage, unit: None, from: None };
            let mut burning = Vec::new();
            for h in &hazards {
                let mut hit = Vec::new();
                self.zombies_near(h.at, h.radius, |z, _| {
                    hit.push(z);
                    true
                });
                match h.effect {
                    Effect::Fire(dps, _) => {
                        burning.push(Blast { from: h.wild.then_some((h.at, 0.0)), ..fire(h.at, h.radius) });
                        hit.iter().for_each(|&z| self.zombies[z].damage += dps * 0.5);
                        self.ignite(h.at, h.radius);
                    }
                    Effect::Cure(_) => self.ash(hit),
                    _ => {}
                }
            }
            if !burning.is_empty() {
                let mut civs = std::mem::take(&mut self.civs);
                civs.retain(|c| !burning.iter().any(|b| self.blast_kills(b, c.pos)));
                self.civs = civs;
                let mut officers = std::mem::take(&mut self.officers);
                officers.iter_mut().for_each(|o| o.dead |= burning.iter().any(|b| self.blast_kills(b, o.pos)));
                self.officers = officers;
            }
            self.hazards = hazards;
        }
        for h in &mut self.hazards {
            h.left -= DT;
        }
        self.hazards.retain(|h| h.left > 0.0);
    }

    /// Kills the zombies `hit` and everything within 5 m of one that dies.
    fn ash(&mut self, mut hit: Vec<usize>) {
        const SPREAD: f32 = 5.0;
        let mut seen = vec![false; self.zombies.len()];
        hit.iter().for_each(|&z| seen[z] = true);
        while let Some(z) = hit.pop() {
            self.zombies[z].damage = f32::MAX;
            self.zombies_near(self.zombies[z].pos, SPREAD, |n, _| {
                if !seen[n] {
                    seen[n] = true;
                    hit.push(n);
                }
                true
            });
        }
    }

    pub fn gassed(&self, at: P) -> bool {
        self.hazards.iter().any(|h| matches!(h.effect, Effect::Gas(_)) && h.at.dist(at) <= h.radius)
    }

    /// Light oil slicks touched by fire; it spreads at 100 m/s.
    fn ignite(&mut self, at: P, radius: f32) {
        for u in &mut self.units {
            if u.kind == Kind::Oil && !u.dead && u.fuse.is_none() && u.pos.dist(at) <= radius + CELL * 0.5 {
                u.fuse = Some(CELL / 100.0);
            }
        }
    }

    fn fire_officers(&mut self) {
        let mut officers = std::mem::take(&mut self.officers);
        // One officer to a cell: the others fan out instead of piling up.
        let mut taken: std::collections::HashSet<usize> = officers.iter().map(|o| self.cell(o.pos)).collect();
        for o in &mut officers {
            // Stun gas freezes friends too: no walking, no shooting.
            if self.gassed(o.pos) {
                continue;
            }
            let c = self.cell(o.pos);
            // Guards walk to the nearest wall under attack and stop about 12 m short of it, after
            // coming back in if they were out hunting. Hunters close in on the horde to about 40 m.
            let hunts = self.hunts(o.station);
            let guard = !hunts && o.station > 0;
            let called_in = guard && o.station != loadout::MILITIA && self.inside[c] == 0;
            let (field, stop) = if hunts {
                (&self.to_horde, steps(15.0))
            } else if called_in {
                (&self.to_home, 0)
            } else if guard {
                (&self.to_attack, 4 * STRAIGHT)
            } else {
                (&self.to_attack, UNREACHED)
            };
            // Only hunters and those coming home go through gates.
            let pass = |b: usize| if hunts || called_in { self.officer_open(b) } else { self.walkable(b) };
            if field.len() > c && field[c] != UNREACHED && field[c] > stop {
                // Coming home they file past each other, or the first one in would plug the gate.
                if let Some(n) = self.downhill(c, field, false, |_, b| pass(b) && (called_in || !taken.contains(&b))) {
                    taken.insert(n);
                    o.pos = self.advance(o.pos, self.center(n), 13.0 * DT, |_, b| pass(b));
                }
            }
            o.cooldown -= DT;
            if o.cooldown > 0.0 {
                continue;
            }
            let (range, hit, damage) = match o.station {
                0 => (self.tune.para_range, 1.0, self.tune.para_damage),
                loadout::MILITIA => (120.0, 0.7, 4.0),
                _ => (120.0, 0.85, 5.0),
            };
            let mut best = None;
            let mut best_d = f32::MAX;
            self.zombies_near(o.pos, range, |i, d| {
                if d < best_d && self.line_of_sight(o.pos, self.zombies[i].pos, None) {
                    best = Some(i);
                    best_d = d;
                }
                true
            });
            o.cooldown = 0.5 / self.rallied(o.pos);
            // Police hit 85% of the time, militia 70%, paratroopers always.
            if let Some(i) = best.filter(|_| hit >= 1.0 || self.rng.f() < hit) {
                let z = self.zombies[i];
                self.zombies[i].damage += self.vs_shield(&z, damage);
                if self.zombies[i].damage >= self.max_hp(&z) {
                    self.fx.push(Fx::Shot(o.pos, self.zombies[i].pos));
                }
            }
        }
        self.officers = officers;
    }

    fn explode(&mut self) {
        let mut i = 0;
        while i < self.blasts.len() {
            self.blasts[i].delay -= DT;
            if self.blasts[i].delay > 0.0 {
                i += 1;
                continue;
            }
            let mut b = self.blasts.swap_remove(i);
            if let Effect::Fire(dps, t) = b.effect {
                if self.has(Perk::HotterFire) {
                    (b.effect, b.radius) = (Effect::Fire(dps * 1.5, t), b.radius * 1.25);
                }
            }
            self.fx.push(Fx::Boom(b.at, b.radius));
            let cloud = match b.effect {
                Effect::Damage => None,
                Effect::Fire(_, t) | Effect::Gas(t) | Effect::Cure(t) => Some(t),
            };
            if let Some(left) = cloud {
                self.hazards.push(Hazard { at: b.at, radius: b.radius, left, effect: b.effect, wild: b.automatic() });
                if matches!(b.effect, Effect::Fire(..)) {
                    self.ignite(b.at, b.radius);
                    self.light_fuel(&b);
                }
                continue;
            }
            self.ignite(b.at, b.radius);
            if self.has(Perk::GasBlasts) && !b.hits_safe_zones {
                self.hazards.push(Hazard { wild: false, at: b.at, radius: b.radius, left: 6.0, effect: Effect::Gas(6.0) });
            }
            let mut hit = Vec::new();
            self.zombies_near(b.at, b.radius, |z, _| {
                hit.push(z);
                true
            });
            // A blast over the middle of a mosh pit breaks it up.
            self.pits.retain(|pit| pit.pos.dist(b.at) > b.radius);
            for z in hit {
                self.zombies[z].damage += b.damage;
                if self.zombies[z].damage >= self.max_hp(&self.zombies[z]) {
                    if let Some(u) = b.unit {
                        self.units[u].kills += 1;
                    }
                }
            }
            let mut civs = std::mem::take(&mut self.civs);
            civs.retain(|c| !self.blast_kills(&b, c.pos));
            self.civs = civs;
            let mut officers = std::mem::take(&mut self.officers);
            officers.iter_mut().for_each(|o| o.dead |= self.blast_kills(&b, o.pos));
            self.officers = officers;
            if b.heavy {
                self.damage_structures(&b);
            } else {
                if b.structure > 0.0 && self.damage_bridges(&b) {
                    self.walls_changed();
                }
                if self.ultra() && b.automatic() {
                    self.wear_held(&b);
                }
            }
            self.light_fuel(&b);
        }
    }

    /// Fuel buildings touched by a blast or fire go up half a second later, zone or no zone.
    fn light_fuel(&mut self, b: &Blast) {
        let w = self.tune.weapons[tuning::FUEL];
        let gas = self.has(Perk::CollapseGas);
        for s in &mut self.specials {
            let poly = &self.map.buildings[s.building].poly;
            if s.ability == Ability::Explosive && !s.destroyed && (point_in(poly, b.at) || Self::edges(poly, true).any(|(p, q)| segment_dist(b.at, p, q) <= b.radius)) {
                (s.destroyed, s.active) = (true, false);
                if gas {
                    self.hazards.push(Hazard { wild: false, at: s.pos, radius: s.radius, left: 8.0, effect: Effect::Gas(8.0) });
                }
                self.blasts.push(Blast { at: s.pos, radius: s.radius, damage: w.damage, delay: w.reload, hits_safe_zones: false, heavy: true, structure: w.damage, effect: Effect::Damage, unit: None, from: None });
            }
        }
    }

    fn damage_structures(&mut self, b: &Blast) {
        let mut broke = false;
        for c in 0..self.wall_hp.len() {
            if self.wall_hp[c] > 0.0 && self.center(c).dist(b.at) <= b.radius {
                self.wall_hp[c] -= b.structure;
                if self.wall_hp[c] <= 0.0 {
                    self.breach(c);
                    broke = true;
                }
            }
        }
        broke |= self.damage_bridges(b);
        if broke {
            self.walls_changed();
        }
        self.damage_buildings(b);
    }

    /// True if one came down.
    fn damage_bridges(&mut self, b: &Blast) -> bool {
        let mut broke = false;
        for i in 0..self.bridges.len() {
            let br = &self.bridges[i];
            if br.down || !br.cells.iter().any(|&c| self.center(c).dist(b.at) <= b.radius) {
                continue;
            }
            self.bridges[i].hp -= b.structure;
            if self.bridges[i].hp <= 0.0 {
                self.collapse(i);
                broke = true;
            }
        }
        broke
    }

    /// A fallen bridge turns into water and drowns whoever stood on it.
    pub fn collapse(&mut self, i: usize) {
        self.bridges[i].down = true;
        self.bridges[i].hp = 0.0;
        let cells = &self.bridges[i].cells;
        if self.has(Perk::CollapseGas) && !cells.is_empty() {
            self.hazards.push(Hazard { wild: false, at: self.center(cells[cells.len() / 2]), radius: 60.0, left: 8.0, effect: Effect::Gas(8.0) });
        }
        for c in self.bridges[i].cells.clone() {
            // Cells shared with a standing bridge stay up.
            if !self.bridges.iter().any(|o| !o.down && o.cells.binary_search(&c).is_ok()) {
                self.terrain[c] = Terrain::Water;
                self.wall_hp[c] = 0.0;
                self.spikes[c] = false;
            }
        }
        let mut zombies = std::mem::take(&mut self.zombies);
        let before = zombies.len();
        zombies.retain(|z| z.kind == Mutant::Swimmer || self.terrain[self.cell(z.pos)] != Terrain::Water);
        self.kills += (before - zombies.len()) as u32;
        self.zombies = zombies;
        let mut civs = std::mem::take(&mut self.civs);
        civs.retain(|c| self.terrain[self.cell(c.pos)] != Terrain::Water);
        self.civs = civs;
        let mut rising = std::mem::take(&mut self.rising);
        rising.retain(|r| self.terrain[self.cell(r.1)] != Terrain::Water);
        self.rising = rising;
        let mut officers = std::mem::take(&mut self.officers);
        officers.retain(|o| self.terrain[self.cell(o.pos)] != Terrain::Water);
        self.officers = officers;
        self.dirty = true;
        self.index_zombies();
    }

    fn bitten(&self, q: P) -> bool {
        let c = self.cell(q);
        let w = self.gw;
        self.zombies_at[c] > 0
            || [c.wrapping_sub(1), c + 1, c.wrapping_sub(w), c + w].iter().any(|&n| n < self.zombies_at.len() && self.zombies_at[n] > 0 && self.walkable(n))
    }

    fn bite(&mut self) {
        let mut turned = Vec::new();
        let mut civs = std::mem::take(&mut self.civs);
        civs.retain(|c| {
            let b = self.bitten(c.pos);
            if b {
                turned.push(c.pos);
            }
            !b
        });
        self.civs = civs;
        let mut officers = std::mem::take(&mut self.officers);
        let mut blown = Vec::new();
        for o in &mut officers {
            if !o.dead && self.bitten(o.pos) {
                if !o.medic_used && self.coverage_by(Ability::Medic, o.pos) > 0 {
                    o.medic_used = true;
                    let mut biter: Option<(usize, f32)> = None;
                    self.zombies_near(o.pos, 2.0 * CELL, |i, d| {
                        if biter.map_or(true, |(_, best)| d < best) {
                            biter = Some((i, d));
                        }
                        true
                    });
                    if let Some((i, _)) = biter {
                        self.zombies[i].damage = f32::MAX;
                    }
                    continue;
                }
                o.dead = true;
                if self.has(Perk::ExplodingOfficers) {
                    if self.ultra() {
                        blown.push(o.pos);
                    }
                    let mut hit = Vec::new();
                    self.zombies_near(o.pos, 10.0, |i, _| {
                        hit.push(i);
                        true
                    });
                    hit.into_iter().for_each(|i| self.zombies[i].damage += 30.0);
                    self.fx.push(Fx::Boom(o.pos, 10.0));
                } else {
                    turned.push(o.pos);
                }
            }
        }
        self.officers = officers;
        blown.into_iter().for_each(|at| self.kill_friends(at, 10.0));
        if !turned.is_empty() {
            self.last_infection = self.time;
        }
        for i in 0..self.horde_bites(turned.len()) {
            turned.push(turned[i % turned.len()]);
        }
        let due = self.time + self.tune.turn_delay;
        self.rising.extend(turned.into_iter().map(|q| (due, q)));
        self.rise();
    }

    /// Seconds until the last stragglers drop, once that is worth showing: not during the opening.
    pub fn dying_in(&self) -> Option<u32> {
        let quiet = self.time - self.last_infection;
        let few = !self.zombies.is_empty() && self.zombies.len() <= self.tune.die_out_count as usize;
        (self.phase == Phase::Battle && few && self.rising.is_empty() && self.time >= 30.0 && quiet >= 5.0).then(|| (self.tune.die_out_wait - quiet).max(0.0).ceil() as u32)
    }

    fn die_out(&mut self) {
        let quiet = self.time - self.last_infection >= self.tune.die_out_wait;
        self.dying_out = quiet && !self.zombies.is_empty() && self.zombies.len() <= self.tune.die_out_count as usize;
        if self.dying_out {
            // A few per step, so the last of them fall over about three seconds.
            let dying = (self.tune.die_out_count as usize).div_ceil((3.0 / DT) as usize);
            let left = self.zombies.len().saturating_sub(dying);
            self.kills += (self.zombies.len() - left) as u32;
            self.zombies.truncate(left);
        }
    }

    fn check_end(&mut self) {
        self.horde_verdict();
        if self.phase != Phase::Battle {
            return;
        }
        if self.saved_percent() < 4.0 {
            self.phase = Phase::Lost;
        } else if self.zombies.is_empty() && self.rising.is_empty() || self.civs.is_empty() {
            // No civilians left in the city but enough flown out: the score is final.
            self.phase = Phase::Won;
        } else {
            // Horde cut off from everyone (blown bridges): count down and call it.
            let stuck = self.tick > 20 && self.rising.is_empty() && self.zombies.iter().all(|z| {
                let c = self.cell(z.pos);
                self.prey[c] == UNREACHED && (z.kind != Mutant::Swimmer || self.swim[c] == UNREACHED)
            });
            self.stalled = if stuck { self.stalled + DT } else { 0.0 };
            if self.stalled >= 15.0 {
                self.phase = Phase::Won;
            }
        }
    }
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
pub(crate) mod tests {
    use super::*;

    /// 600 m square, a river down the middle with one bridge, one building.
    pub fn test_map() -> Map {
        Map::parse(
            "zmap 1\nname T\nsize 600 600\nW 280 0 320 0 320 600 280 600\nG 10 270 300 330 300\nB 12 100 100 130 100 130 130 100 130\n",
        )
        .unwrap()
    }

    fn square(x: f32, y: f32, s: f32) -> Vec<P> {
        vec![p(x, y), p(x + s, y), p(x + s, y + s), p(x, y + s)]
    }

    #[test]
    fn a_slanted_outline_is_watertight() {
        let mut g = Game::new(test_map(), 500, 1);
        g.cash = 100_000;
        let poly = vec![p(40.0, 200.0), p(131.0, 37.0), p(260.0, 111.0), p(233.0, 287.0), p(97.0, 341.0)];
        g.add_wall(poly, true).unwrap();
        // Flood from the map corner through everything but wall, stepping in all eight directions.
        let (w, h) = (g.gw as isize, g.gh as isize);
        let mut seen = vec![false; (w * h) as usize];
        let mut todo = vec![0isize];
        seen[0] = true;
        while let Some(c) = todo.pop() {
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)] {
                let (x, y) = (c % w + dx, c / w + dy);
                let n = y * w + x;
                if x >= 0 && y >= 0 && x < w && y < h && !seen[n as usize] && g.wall_hp[n as usize] <= 0.0 {
                    seen[n as usize] = true;
                    todo.push(n);
                }
            }
        }
        let inside = (0..seen.len()).filter(|&c| g.inside[c] > 0 && g.wall_hp[c] <= 0.0);
        assert!(inside.clone().count() > 1000);
        assert!(inside.clone().all(|c| !seen[c]), "the outside reaches in");
    }

    #[test]
    fn safe_zone_is_walled_all_round() {
        let mut g = Game::new(test_map(), 500, 1);
        g.cash = 100_000;
        // Crosses the river, so some of the outline is over water.
        g.add_wall(square(260.0, 90.0, 80.0), true).unwrap();
        // Middle of every edge, the closing one and the one in the water included.
        for q in [p(300.0, 90.0), p(340.0, 130.0), p(300.0, 170.0), p(260.0, 130.0)] {
            assert!(g.gate_cells(q).iter().any(|&c| g.wall_hp[c] > 0.0), "no wall at {} {}", q.x, q.y);
        }
    }

    #[test]
    fn an_upgraded_gate_holds_longer_and_warns_at_its_own_quarter() {
        let walled = || {
            let mut g = Game::new(test_map(), 0, 1);
            g.cash = 100_000;
            g.add_wall(vec![p(60.0, 300.0), p(120.0, 300.0), p(120.0, 360.0), p(60.0, 360.0)], true).unwrap();
            g.add_gate(p(120.0, 330.0)).unwrap();
            g
        };
        let chew = |level: usize| {
            let mut g = walled();
            g.outbreaks.clear();
            g.tune.die_out_count = 0;
            let cash = g.cash;
            for _ in 0..level {
                g.upgrade(g.gates[0].at).unwrap();
            }
            assert_eq!((g.gates[0].level, g.gate_hp(0).1, g.zones[0].level), (level, WALL_HP[level], 0));
            let paid = cash - g.cash;
            g.civs = vec![Civ { pos: p(90.0, 330.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
            g.initial_civs = 1;
            g.start();
            for i in 0..5 {
                g.spawn_zombie(p(135.0, 326.0 + i as f32 * 2.0));
            }
            let ticks = (1..20_000).find(|_| {
                g.step();
                g.gate_hp(0).0 <= 0.0
            });
            (ticks.expect("never broke"), paid)
        };
        let ((weak, free), (strong, paid)) = (chew(0), chew(2));
        assert!(strong > 2 * weak, "{weak} then {strong} ticks");
        assert_eq!((free, paid), (0, GATE_UPGRADE[0] + GATE_UPGRADE[1]));

        let mut g = walled();
        g.upgrade_gate(0).unwrap();
        // 700 HP is over a quarter of a plain wall, under a quarter of this gate.
        for c in 0..g.wall_hp.len() {
            if g.gate[c] && g.wall_hp[c] > 0.0 {
                g.wall_hp[c] = 700.0;
            }
        }
        assert_eq!(g.alerts().len(), 1);
        g.upgrade(p(60.0, 330.0)).unwrap();
        assert_eq!((g.gates[0].level, g.zones[0].level, g.gate_hp(0).1), (1, 1, WALL_HP[1]));
        g.upgrade(p(60.0, 330.0)).unwrap();
        assert_eq!((g.gates[0].level, g.zones[0].level, g.gate_hp(0).1), (1, 2, WALL_HP[1]), "wall upgrades leave the gate alone");
        let cash = g.cash;
        g.sell_gate(0).unwrap();
        assert_eq!(g.cash - cash, GATE_COST + GATE_UPGRADE[0]);
    }

    #[test]
    fn the_checklist_and_the_gate_warning_follow_the_plan() {
        let mut g = Game::new(test_map(), 0, 1);
        g.cash = 100_000;
        assert_eq!((g.starter_ticks(), g.ready_warning().is_some()), ([false; 3], true));
        g.add_wall(vec![p(20.0, 400.0), p(120.0, 400.0), p(120.0, 500.0), p(20.0, 500.0)], true).unwrap();
        assert_eq!((g.starter_ticks(), g.ready_warning().is_some()), ([true, false, false], true));
        g.add_gate(p(120.0, 450.0)).unwrap();
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        assert_eq!((g.starter_ticks(), g.ready_warning().is_some()), ([true; 3], false));
    }

    #[test]
    fn gates_need_open_ground() {
        let mut g = Game::new(test_map(), 500, 1);
        g.cash = 100_000;
        // The wall's left edge runs along x = 115, through the building (100..130).
        g.add_wall(square(115.0, 80.0, 100.0), true).unwrap();
        assert_eq!(g.add_gate(p(115.0, 101.0)), Err("A building is in the way"));
        assert_eq!(g.add_gate(p(115.0, 98.0)), Err("A building is in the way"), "half the gate on it");
        g.add_gate(p(115.0, 160.0)).unwrap();
    }

    #[test]
    fn no_horde_starts_in_a_safe_zone() {
        let mut g = Game::new(test_map(), 2000, 1);
        g.cash = 100_000;
        let zone = square(60.0, 200.0, 100.0);
        g.add_wall(zone.clone(), true).unwrap();
        g.outbreaks = vec![p(110.0, 250.0), p(175.0, 250.0)];
        g.start();
        for &o in &g.outbreaks {
            assert!(!point_in(&zone, o));
            assert!(Game::edges(&zone, true).all(|(a, b)| segment_dist(o, a, b) >= OUTBREAK_GAP));
        }
        assert!(g.zombies.iter().all(|z| !point_in(&zone, z.pos)));
    }

    #[test]
    fn money_and_refunds() {
        assert_eq!(starting_cash(8142, &Tuning::default()), 1855);
        let mut g = Game::new(test_map(), 500, 1);
        let start = g.cash;
        g.add_wall(square(90.0, 90.0, 60.0), true).unwrap();
        g.add_gate(p(120.0, 150.0)).unwrap();
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        assert!(g.cash < start);
        assert!(g.place(Kind::Sniper, p(115.0, 115.0)).is_err(), "one gun per roof");
        g.upgrade(p(115.0, 115.0)).unwrap();
        g.refund(p(90.0, 120.0)).unwrap();
        g.refund(p(115.0, 115.0)).unwrap();
        assert_eq!(g.cash, start);
        assert!(g.add_wall(square(10.0, 10.0, 500.0), true).is_err(), "coverage cap");
    }

    #[test]
    fn walls_block_until_chewed_through() {
        let mut g = Game::new(test_map(), 0, 1);
        g.outbreaks.clear();
        g.add_wall(square(60.0, 300.0, 60.0), true).unwrap();
        g.civs = vec![Civ { pos: p(90.0, 330.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        g.start();
        for i in 0..40 {
            g.spawn_zombie(p(20.0 + (i % 5) as f32, 320.0 + i as f32 / 2.0));
        }
        let mut t = 0;
        while !g.zones[0].breached && t < 4000 {
            assert_eq!(g.civs.len(), 1, "nobody is bitten through an intact wall");
            g.step();
            t += 1;
        }
        assert!(g.zones[0].breached, "horde chews through");
        for _ in 0..600 {
            g.step();
        }
        assert_eq!(g.phase, Phase::Lost);
    }

    #[test]
    fn guns_kill_and_bridge_collapse_cuts_the_horde_off() {
        let mut g = Game::new(test_map(), 0, 1);
        g.outbreaks.clear();
        g.civs = vec![Civ { pos: p(500.0, 500.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        g.start();
        g.collapse(0);
        for i in 0..30 {
            g.spawn_zombie(p(135.0 + i as f32, 125.0));
        }
        for _ in 0..1200 {
            g.step();
        }
        assert_eq!(g.zombies.len(), 0);
        assert_eq!(g.civs.len(), 1);
        assert_eq!(g.phase, Phase::Won);
    }

    #[test]
    fn surcharge_follows_the_walls() {
        let mut g = Game::new(test_map(), 500, 1);
        let start = g.cash;
        g.add_wall(square(90.0, 90.0, 60.0), true).unwrap();
        g.place(Kind::Turret, p(115.0, 115.0)).unwrap();
        g.refund(p(90.0, 120.0)).unwrap();
        assert_eq!(start - g.cash, 108, "outside price once the zone is gone");
        g.refund(p(115.0, 115.0)).unwrap();
        assert_eq!(g.cash, start);
    }

    #[test]
    fn civilians_use_gates_on_every_side() {
        for gate in [p(420.0, 360.0), p(450.0, 390.0), p(480.0, 360.0), p(450.0, 330.0)] {
            let mut g = Game::new(test_map(), 0, 1);
            g.outbreaks.clear();
            g.add_wall(square(420.0, 330.0, 60.0), true).unwrap();
            g.add_gate(gate).unwrap();
            let out = p(gate.x + (gate.x - 450.0), gate.y + (gate.y - 360.0));
            g.civs = vec![Civ { pos: out, off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
            g.initial_civs = 1;
            g.start();
            g.spawn_zombie(p(50.0, 50.0));
            g.zombies[0].stun = 1e9;
            for _ in 0..600 {
                g.step();
            }
            let c = g.cell(g.civs[0].pos);
            assert!(g.inside[c] > 0 && !g.gate[c], "gate {gate:?}");
        }
    }

    #[test]
    fn one_alert_per_damaged_stretch() {
        let mut g = Game::new(test_map(), 0, 1);
        g.add_wall(square(60.0, 300.0, 60.0), true).unwrap();
        assert!(g.alerts().is_empty());
        let wall: Vec<usize> = (0..g.wall_hp.len()).filter(|&c| g.wall_hp[c] > 0.0).take(3).collect();
        for &c in &wall {
            g.wall_hp[c] *= 0.2;
        }
        assert_eq!(g.alerts().len(), 1);
    }

    #[test]
    fn stuck_stragglers_die_out_after_a_quiet_spell() {
        let mut g = Game::new(test_map(), 0, 1);
        g.outbreaks.clear();
        g.civs = vec![Civ { pos: p(500.0, 500.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        g.start();
        for i in 0..50 {
            g.spawn_zombie(p(100.0 + i as f32, 200.0));
        }
        g.zombies.iter_mut().for_each(|z| z.stun = 1e9);
        let steps = |g: &mut Game, s: f32| (0..(s / DT) as usize).for_each(|_| g.step());
        steps(&mut g, 59.0);
        assert_eq!(g.zombies.len(), 50, "not before the wait is over");
        steps(&mut g, 5.0);
        assert!(g.zombies.is_empty());
        assert_eq!(g.phase, Phase::Won);
    }

    #[test]
    fn outbreaks_change_with_the_seed() {
        let mut g = Game::new(test_map(), 500, 1);
        let mut at = |seed| {
            g.randomize_outbreaks(seed);
            assert!(!g.outbreaks.is_empty() && g.outbreaks.iter().all(|&o| g.open_terrain(g.cell(o))));
            g.outbreaks.iter().map(|o| (o.x as i32, o.y as i32)).collect::<Vec<_>>()
        };
        assert_ne!(at(2), at(3));
    }

    #[test]
    fn closest_person_wins_and_empty_walls_are_left_alone() {
        // (exposed person's position, is the wall between chewed)
        for (other, chewed) in [(p(40.0, 390.0), false), (p(500.0, 500.0), true)] {
            let mut g = Game::new(test_map(), 0, 1);
            g.outbreaks.clear();
            g.add_wall(square(60.0, 300.0, 60.0), true).unwrap();
            g.add_wall(square(10.0, 200.0, 60.0), true).unwrap();
            let civ = |q| Civ { pos: q, off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 };
            g.civs = vec![civ(p(70.0, 330.0)), civ(other)];
            g.initial_civs = 2;
            g.tune.civ_calm_speed = 0.0;
            g.start();
            g.spawn_zombie(p(40.0, 330.0));
            let empty = g.cell(p(40.0, 260.0));
            let full = (g.wall_hp.iter().sum::<f32>(), g.wall_hp[empty]);
            let mut bitten = false;
            (g.tune.civ_panic_speed, g.tune.civ_panic_radius) = (0.0, 0.0);
            for _ in 0..160 {
                g.step();
                // With someone exposed and closer, stop as soon as they are caught.
                bitten |= g.civs.len() < 2;
                if bitten {
                    break;
                }
            }
            assert_eq!(bitten, !chewed);
            assert_eq!(g.wall_hp.iter().sum::<f32>() < full.0, chewed);
            assert_eq!(g.wall_hp[empty], full.1, "nobody inside, nobody cares");
        }
    }

    #[test]
    fn outbreaks_keep_away_from_the_edge() {
        let mut g = Game::new(test_map(), 2000, 1);
        let margin = g.tune.outbreak_edge_margin * 600.0;
        for seed in 0..20 {
            g.randomize_outbreaks(seed);
            for o in &g.outbreaks {
                assert!(o.x >= margin && o.y >= margin && o.x <= 600.0 - margin && o.y <= 600.0 - margin);
            }
        }
    }

    #[test]
    fn bigger_areas_get_more_hordes() {
        let mut g = Game::new(test_map(), 2000, 1);
        g.randomize_outbreaks(1);
        assert_eq!(g.outbreaks.len(), 3);
        g.tune.outbreaks_per_km2 = 25.0;
        g.randomize_outbreaks(1);
        assert_eq!(g.outbreaks.len(), 9);
    }

    #[test]
    fn sight_over_ground_with_no_building_does_not_panic() {
        let mut g = Game::new(test_map(), 0, 1);
        let c = g.cell(p(50.0, 50.0));
        g.terrain[c] = Terrain::Building;
        assert!(g.line_of_sight(p(20.0, 50.0), p(80.0, 50.0), None));
    }

    #[test]
    fn our_blasts_spare_only_the_sheltered() {
        let mut g = Game::new(test_map(), 0, 1);
        g.add_wall(square(60.0, 300.0, 60.0), true).unwrap();
        let blast = |x, y| Blast { at: p(x, y), radius: 30.0, damage: 1.0, delay: 0.0, hits_safe_zones: false, heavy: false, structure: 0.0, effect: Effect::Damage, unit: None, from: None };
        assert!(!g.blast_kills(&blast(90.0, 330.0), p(90.0, 330.0)));
        assert!(g.blast_kills(&blast(200.0, 500.0), p(200.0, 500.0)));
        g.zones[0].breached = true;
        assert!(g.blast_kills(&blast(90.0, 330.0), p(90.0, 330.0)));
    }

    #[test]
    fn outside_guns_wait_and_new_weapons_work() {
        let mut g = Game::new(test_map(), 0, 1);
        g.outbreaks.clear();
        g.cash = 100_000;
        g.civs = vec![Civ { pos: p(500.0, 500.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        g.add_wall(square(90.0, 90.0, 60.0), true).unwrap();
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        g.place(Kind::Napalm, p(100.0, 500.0)).unwrap();
        g.place(Kind::Oil, p(130.0, 500.0)).unwrap();
        g.start();
        // The zone is empty, so it counts as outside.
        assert_eq!((g.units[0].cooldown, g.units[0].reloads), (12.0, 10));
        g.detonate_c4().unwrap();
        g.spawn_zombie(p(100.0, 505.0));
        g.spawn_zombie(p(20.0, 20.0));
        g.zombies.iter_mut().for_each(|z| z.stun = 1e9);
        for _ in 0..40 {
            g.step();
        }
        assert_eq!(g.zombies.len(), 1, "napalm burns");
        assert!(g.units[2].dead, "oil catches from the napalm");
        g.tune.weapons[Kind::ChemMine as usize].lasts = 1.0;
        g.units.push(Unit { kind: Kind::ChemMine, pos: p(20.0, 20.0), ..g.units[2].clone() });
        let mine = g.units.last_mut().unwrap();
        (mine.dead, mine.fuse, mine.cooldown) = (false, None, 0.0);
        g.zombies[0].stun = 0.0;
        (g.tune.zombie_speed_min, g.tune.zombie_speed_max) = (0.0, 0.0);
        for _ in 0..70 {
            g.step();
        }
        assert!(g.zombies[0].stun > 0.0, "chemical mine stuns");
    }

    #[test]
    fn horde_crosses_the_bridge() {
        let mut g = Game::new(test_map(), 0, 1);
        g.outbreaks.clear();
        g.civs = vec![Civ { pos: p(500.0, 300.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
        g.initial_civs = 1;
        g.start();
        g.spawn_zombie(p(100.0, 300.0));
        for _ in 0..1200 {
            g.step();
        }
        assert!(g.civs.is_empty());
    }
}

#[cfg(test)]
mod rooftop_tests {
    use super::*;

    fn gun(kind: Kind, building: usize) -> Unit {
        Unit { kind, pos: p(0.0, 0.0), building: Some(building), level: 0, base: 0, paid: 0, aim: 0.0, ammo: 0, reloads: 0, cooldown: 0.0, fuse: None, dead: false, kills: 0 }
    }

    #[test]
    fn prices_and_reach_by_width_and_height() {
        // A 20 m wide roof 30 m high, and a 100 m wide one 600 m high.
        let map = Map::parse("zmap 1\nsize 900 900\nB 30 100 100 120 100 120 120 100 120\nB 600 300 300 400 300 400 400 300 400\n").unwrap();
        let mut g = Game::new(map, 0, 1);
        // Outside costs a fifth more.
        assert_eq!(g.quote_unit(Kind::Garrison, p(110.0, 110.0)).unwrap().0, 60);
        assert_eq!(g.quote_unit(Kind::Garrison, p(350.0, 350.0)).unwrap().0, 225);
        assert_eq!(g.quote_unit(Kind::Garrison, p(350.0, 350.0)).unwrap().1, 270);
        assert_eq!(g.reach(&gun(Kind::Garrison, 0)).unwrap().1, 82.5);
        assert_eq!(g.reach(&gun(Kind::Garrison, 1)).unwrap().1, 262.5);
        assert_eq!(g.reach(&gun(Kind::Sniper, 0)).unwrap(), (80.0, 541.0));
        assert_eq!(g.reach(&gun(Kind::Sniper, 1)).unwrap(), (500.0, 2515.0));
        assert_eq!(g.reach(&gun(Kind::Mlrs, 1)).unwrap(), (200.0, 1200.0));
        for kind in [Kind::Turret, Kind::Railgun, Kind::Howitzer] {
            assert_eq!(g.reach(&gun(kind, 1)).unwrap().1, g.tune.weapons[kind as usize].range);
        }
        g.cash = 10_000;
        g.place(Kind::Howitzer, p(110.0, 110.0)).unwrap();
        assert_eq!(g.quote_unit(Kind::Howitzer, p(350.0, 350.0)).unwrap().0, 600);
    }
}

#[cfg(test)]
mod special_tests {
    use super::*;

    #[test]
    fn all_fifteen_abilities_are_offered_by_class() {
        let of = |class| Ability::ALL.iter().filter(|a| a.class() == class).count();
        assert_eq!(["Civic", "Armory", "Trade", "Medic", "Airlift", "Evacuate", "Fuel"].map(of), [4, 4, 3, 1, 1, 1, 1]);
    }

    /// The test map with its building (100..130) made special.
    fn game(ability: Ability) -> Game {
        let mut m = tests::test_map();
        m.specials.push((0, ability));
        let mut g = Game::new(m, 0, 1);
        g.outbreaks.clear();
        g.initial_civs = 1;
        g
    }

    fn enclose(g: &mut Game) {
        g.cash = 10_000;
        g.add_wall(vec![p(60.0, 60.0), p(180.0, 60.0), p(180.0, 180.0), p(60.0, 180.0)], true).unwrap();
    }

    fn civ(x: f32, y: f32) -> Civ {
        Civ { pos: p(x, y), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }
    }

    /// Battle with a frozen zombie far away, so nothing ends the game.
    fn run(g: &mut Game, seconds: f32) {
        if g.phase == Phase::Planning {
            g.start();
            g.spawn_zombie(p(560.0, 560.0));
            g.zombies[0].stun = 1e9;
        }
        for _ in 0..(seconds / DT).round() as usize {
            g.step();
        }
    }

    #[test]
    fn chosen_ability_is_same_class_and_carries_over() {
        let mut g = game(Ability::Supply);
        assert!(g.set_ability(0, Ability::Budget).is_err());
        g.set_ability(0, Ability::CommandPost).unwrap();
        assert_eq!((g.specials[0].ability, g.specials[0].radius), (Ability::CommandPost, 650.0));
        let mut m = (*g.map).clone();
        m.stages = vec![vec![p(0.0, 0.0), p(m.w, 0.0), p(m.w, m.h), p(0.0, m.h)]];
        g.map = Arc::new(m);
        assert_eq!(g.next_stage().unwrap().specials[0].ability, Ability::CommandPost);
        g.start();
        assert!(g.set_ability(0, Ability::Supply).is_err(), "planning only");
    }

    #[test]
    fn a_stage_opened_on_its_own_gets_the_earlier_cash() {
        let map = || Map::parse(include_str!("../maps/paris.map")).unwrap();
        let open = |stage| Game::opened(map(), civ_base(&map()), 1, stage, Rules::default()).cash;
        let own = |stage| Game::new_stage(map(), civ_base(&map()), 1, stage).cash;
        assert_eq!((open(1), open(3)), (own(1), own(1) + own(2) + own(3)));
    }

    #[test]
    fn needs_the_whole_footprint_and_an_intact_zone() {
        let mut g = game(Ability::Supply);
        g.add_wall(vec![p(60.0, 60.0), p(120.0, 60.0), p(120.0, 180.0), p(60.0, 180.0)], true).unwrap();
        assert!(!g.specials[0].active, "half inside is not enough");
        g.refund_all();
        enclose(&mut g);
        assert!(g.specials[0].active);
        let c = (0..g.wall_hp.len()).find(|&c| g.wall_hp[c] > 0.0).unwrap();
        g.breach(c);
        g.walls_changed();
        assert!(!g.specials[0].active);
    }

    #[test]
    fn two_per_class_per_cell_largest_first() {
        let m = Map::parse("zmap 1\nname T\nsize 600 600\nB 9 10 10 20 10 20 20\nB 9 100 100 160 100 160 160\nB 9 200 200 230 200 230 230\nS radio 0\nS police 1\nS broadcast 2\n").unwrap();
        let g = Game::new(m, 0, 1);
        assert_eq!(g.specials.iter().map(|s| s.building).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn guns_turn_to_their_target_but_cones_stay() {
        for kind in [Kind::Turret, Kind::Garrison, Kind::Sniper] {
            let mut g = Game::new(Map::parse("zmap 1\nname T\nsize 600 600\nB 20 100 100 130 100 130 130 100 130\n").unwrap(), 0, 1);
            g.outbreaks.clear();
            (g.initial_civs, g.cash, g.tune.outside_delay) = (1, 10_000, 0.0);
            g.civs = vec![civ(500.0, 500.0)];
            g.place(kind, p(115.0, 115.0)).unwrap();
            g.start();
            let at = p(g.units[0].pos.x + 74.0, g.units[0].pos.y);
            g.units[0].aim = if kind == Kind::Sniper { 0.1 } else { 2.0 };
            g.spawn_zombie(at);
            (g.zombies[0].stun, g.zombies[0].damage) = (1e9, -1e9);
            let before = g.units[0].ammo;
            for _ in 0..40 {
                g.step();
            }
            assert!(g.units[0].ammo < before, "{kind:?} fired");
            let want = if kind == Kind::Sniper { 0.1 } else { 0.0 };
            assert!((g.units[0].aim - want).abs() < 0.05, "{kind:?} points at {}", g.units[0].aim);
        }
    }

    /// A gun on the special roof, walls or not.
    fn roof_gun(g: &mut Game, kind: Kind) -> Unit {
        g.cash = 10_000;
        g.place(kind, p(115.0, 115.0)).unwrap();
        g.units[0].clone()
    }

    #[test]
    fn roof_range_and_reduced_cost_need_no_walls() {
        let mut plain = game(Ability::Speed);
        let base = roof_gun(&mut plain, Kind::Sniper);
        let reach = plain.reach(&base).unwrap().1;
        let mut g = game(Ability::Range);
        let u = roof_gun(&mut g, Kind::Sniper);
        assert!((g.reach(&u).unwrap().1 - 1.4 * reach).abs() < 0.1);
        let mut g = game(Ability::Discount);
        let u = roof_gun(&mut g, Kind::Sniper);
        assert_eq!(u.paid, (base.paid as f32 * 0.4).round() as i32);
        g.upgrade(u.pos).unwrap();
        // 50 + 100 at +20%, less 60%.
        assert_eq!(g.units[0].paid, 72);
    }

    #[test]
    fn speed_fires_faster() {
        let shots = |ability| {
            let mut g = game(ability);
            roof_gun(&mut g, Kind::Garrison);
            g.tune.outside_delay = 0.0;
            g.civs = vec![civ(500.0, 500.0)];
            run(&mut g, DT);
            g.spawn_zombie(p(150.0, 115.0));
            g.zombies.iter_mut().for_each(|z| (z.stun, z.damage) = (1e9, -1e9));
            let full = g.units[0].ammo;
            run(&mut g, 2.0);
            full - g.units[0].ammo
        };
        let (slow, fast) = (shots(Ability::Range), shots(Ability::Speed));
        assert!((fast as f32 / slow as f32 - 1.6).abs() < 0.1, "{slow} {fast}");
    }

    #[test]
    fn militia_arms_a_third_when_its_zone_is_breached() {
        let mut g = game(Ability::Militia);
        enclose(&mut g);
        g.civs = (0..100).map(|i| civ(70.0 + (i % 10) as f32, 140.0 + (i / 10) as f32)).collect();
        run(&mut g, DT);
        assert!(g.officers.is_empty());
        let wall = (0..g.wall_hp.len()).find(|&c| g.wall_hp[c] > 0.0).unwrap();
        g.breach(wall);
        g.walls_changed();
        assert_eq!((g.officers.len(), g.civs.len()), (35, 65));
    }

    #[test]
    fn police_can_be_told_to_pursue() {
        let mut g = game(Ability::Police);
        enclose(&mut g);
        assert!(!g.hunts(1));
        g.specials[0].pursue = true;
        assert!(g.hunts(1));
    }

    #[test]
    fn budget_discounts_and_follows_the_walls() {
        let mut g = game(Ability::Budget);
        g.cash = 10_000;
        g.place(Kind::Mine, p(150.0, 150.0)).unwrap();
        enclose(&mut g);
        assert_eq!(g.units[0].paid, 12);
        g.place(Kind::Turret, p(115.0, 115.0)).unwrap();
        assert_eq!(g.units[1].paid, 72);
        g.refund_all();
        assert_eq!(g.cash, starting_cash(1, &g.tune));
    }

    #[test]
    fn airlifted_civilians_stay_saved() {
        for ability in [Ability::Airlift, Ability::Evacuate] {
            let mut g = game(ability);
            enclose(&mut g);
            g.civs = (0..12).map(|i| civ(70.0 + i as f32, 150.0)).collect();
            g.initial_civs = 12;
            run(&mut g, 1.0);
            assert_eq!((g.airlifted, g.civs.len()), (5, 7));
            run(&mut g, 3.0);
            assert_eq!((g.airlifted, g.saved_percent(), g.phase), (12, 100.0, Phase::Won));
        }
    }

    #[test]
    fn pursuing_police_leave_by_the_gate_and_kill_far_from_the_zone() {
        let play = |pursue: bool| {
            let mut g = game(Ability::Police);
            enclose(&mut g);
            g.add_gate(p(120.0, 180.0)).unwrap();
            g.tune.die_out_count = 0;
            g.specials[0].pursue = pursue;
            g.civs = vec![civ(100.0, 100.0)];
            g.start();
            // Held still, 250 m south of the zone: out of range from inside it.
            for i in 0..10 {
                g.spawn_zombie(p(110.0 + i as f32 * 3.0, 430.0));
                g.zombies[i].stun = 1e9;
            }
            for _ in 0..(90.0 / DT) as usize {
                g.step();
            }
            let out = g.officers.iter().filter(|o| g.inside[g.cell(o.pos)] == 0).count();
            let (kills, left) = (g.kills, g.zombies.len());
            // Called off the hunt, they come back in (a frozen zombie keeps the battle going).
            g.spawn_zombie(p(560.0, 560.0));
            g.zombies.last_mut().unwrap().stun = 1e9;
            g.specials[0].pursue = false;
            g.phase = Phase::Battle;
            for _ in 0..(60.0 / DT) as usize {
                g.step();
            }
            assert!(g.officers.iter().all(|o| g.inside[g.cell(o.pos)] > 0), "left outside");
            (kills, out, left)
        };
        assert_eq!(play(false), (0, 0, 10), "guards stay behind their walls");
        let (kills, out, left) = play(true);
        assert!(kills == 10 && left == 0 && out > 0, "{kills} killed, {out} outside");
    }

    #[test]
    fn hunters_go_after_the_zombies_away_from_the_walls_first() {
        let mut g = game(Ability::Police);
        enclose(&mut g);
        g.add_gate(p(120.0, 180.0)).unwrap();
        g.specials[0].pursue = true;
        g.civs = vec![civ(100.0, 100.0)];
        g.start();
        let (besieger, roamer) = (p(120.0, 195.0), p(120.0, 430.0));
        g.spawn_zombie(besieger);
        g.spawn_zombie(roamer);
        g.zombies.iter_mut().for_each(|z| z.stun = 1e9);
        g.officers.push(Officer { pos: p(150.0, 150.0), cooldown: 1e9, dead: false, station: 1, medic_used: false });
        for _ in 0..20 {
            g.run_cards();
            g.tick += 1;
        }
        assert!(g.to_horde[g.cell(roamer)] == 0 && g.to_horde[g.cell(besieger)] > 0);
    }

    #[test]
    fn police_send_officers_who_walk_to_the_attacked_wall() {
        let mut g = game(Ability::Police);
        enclose(&mut g);
        g.civs = vec![civ(500.0, 500.0)];
        run(&mut g, 4.1);
        assert_eq!(g.officers.len(), 2);
        let wall = g.cell(p(180.0, 120.0));
        let before = g.officers[0].pos.dist(g.center(wall));
        let mut field = std::mem::take(&mut g.to_attack);
        g.flood(&mut field, std::iter::once(wall), UNREACHED - 1, |g, _, b| g.walkable(b));
        g.to_attack = field;
        g.fire_officers();
        assert!(g.officers[0].pos.dist(g.center(wall)) < before);
    }

    #[test]
    fn medic_saves_an_officer_once() {
        let mut g = game(Ability::Medic);
        enclose(&mut g);
        g.officers.push(Officer { pos: p(150.0, 150.0), cooldown: 9.0, dead: false, station: 0, medic_used: false });
        g.spawn_zombie(p(150.0, 150.0));
        g.index_zombies();
        g.bite();
        assert!(!g.officers[0].dead && g.zombies[0].damage > 1e9);
        g.bite();
        assert!(g.officers[0].dead);
    }

    #[test]
    fn repair_heals_standing_walls() {
        let mut g = game(Ability::Repair);
        enclose(&mut g);
        g.civs = vec![civ(500.0, 500.0)];
        let c = (0..g.wall_hp.len()).find(|&c| g.wall_hp[c] > 0.0).unwrap();
        g.wall_hp[c] = 100.0;
        run(&mut g, 2.0);
        assert_eq!(g.wall_hp[c], 180.0);
    }

    #[test]
    fn broadcast_calls_distant_civilians_in() {
        let mut g = game(Ability::Broadcast);
        enclose(&mut g);
        g.add_gate(p(120.0, 180.0)).unwrap();
        g.civs = vec![civ(120.0, 420.0)];
        run(&mut g, 14.0);
        assert!(g.inside[g.cell(g.civs[0].pos)] > 0);
    }

    #[test]
    fn supply_command_post_and_radio_boost_guns() {
        // one second of a garrison shooting at an unkillable zombie
        let fire = |ability, at: P| {
            let mut g = game(ability);
            enclose(&mut g);
            g.civs = vec![civ(100.0, 100.0), civ(500.0, 500.0)];
            g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
            g.start();
            g.spawn_zombie(at);
            g.zombies[0].stun = 1e9;
            g.zombies[0].damage = -1e9;
            for _ in 0..20 {
                g.step();
            }
            g
        };
        let near = p(150.0, 160.0);
        let used = |g: Game| magazine(&g.tune, Kind::Garrison, 0) - g.units[0].ammo;
        let (plain, boosted) = (used(fire(Ability::Medic, near)), used(fire(Ability::CommandPost, near)));
        assert!((19..=22).contains(&plain) && (24..=28).contains(&boosted), "{plain} {boosted}");
        // garrison range here is 109 m; this zombie is about 135 m away
        let far = p(115.0, 250.0);
        assert_eq!(used(fire(Ability::Medic, far)), 0);
        assert!(used(fire(Ability::RadioTower, far)) > 0);
        for (ability, wait) in [(Ability::Medic, 6.0), (Ability::Supply, 6.0 / 1.3)] {
            let mut g = fire(ability, near);
            g.units[0].ammo = 0;
            g.units[0].cooldown = 0.0;
            g.step();
            assert!((g.units[0].cooldown - wait).abs() < 0.01);
        }
    }

    /// Choose, enclose, start, step with zombies on the move; each against a building without that ability.
    #[test]
    fn abilities_take_effect_in_a_running_battle() {
        use Ability::*;
        // The building starts on another ability of its class, then the player picks `ability`.
        let chosen = |ability: Ability| {
            let first = Ability::ALL.into_iter().find(|a| a.class() == ability.class()).unwrap();
            let mut g = game(first);
            g.set_ability(0, ability).unwrap();
            g.tune.outside_delay = 0.0;
            g.cash = 10_000;
            g
        };
        let go = |g: &mut Game, zombies: &[P], frozen: bool, seconds: f32| {
            g.start();
            for &q in zombies {
                g.spawn_zombie(q);
            }
            if frozen {
                g.zombies.iter_mut().for_each(|z| (z.stun, z.damage) = (1e9, -1e9));
            }
            for _ in 0..(seconds / DT) as usize {
                g.step();
            }
        };
        // A garrison on the special roof, shooting for a minute at one zombie that cannot die.
        let shots = |ability, zombie: P| {
            let mut g = chosen(ability);
            enclose(&mut g);
            g.civs = vec![civ(70.0, 70.0), civ(500.0, 500.0)];
            g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
            // Ammunition gone over a minute, reloads included.
            let mut used = 0;
            g.start();
            g.spawn_zombie(zombie);
            (g.zombies[0].stun, g.zombies[0].damage) = (1e9, -1e9);
            for _ in 0..(60.0 / DT) as usize {
                let before = g.units[0].ammo;
                g.step();
                used += before.saturating_sub(g.units[0].ammo);
            }
            used
        };
        let (near, far) = (p(150.0, 160.0), p(115.0, 240.0));
        let plain = shots(Discount, near);
        for better in [Supply, CommandPost, Speed] {
            let used = shots(better, near);
            assert!(used > plain, "{better:?}: {used} rounds against {plain}");
        }
        assert_eq!(shots(Discount, far), 0);
        for longer in [RadioTower, Range] {
            assert!(shots(longer, far) > 0, "{longer:?}");
        }

        // A ship bought before the walls gets the discount once they close.
        let mut g = chosen(Budget);
        let gw = g.gw;
        g.terrain.iter_mut().enumerate().filter(|(c, _)| c / gw > 65).for_each(|(_, t)| *t = Terrain::Water);
        g.place_ship(p(250.0, 260.0)).unwrap();
        let full = g.vehicles[0].paid;
        enclose(&mut g);
        assert_eq!(g.vehicles[0].paid, (full as f32 * 0.8).round() as i32);

        for (ability, paid) in [(Budget, 72), (Repair, 90)] {
            let mut g = chosen(ability);
            enclose(&mut g);
            g.place(Kind::Turret, p(115.0, 115.0)).unwrap();
            assert_eq!(g.units[0].paid, paid, "{ability:?}");
        }

        // Zombies chewing the south wall.
        let horde: Vec<P> = (0..40).map(|i| p(80.0 + 2.0 * i as f32, 186.0)).collect();
        let wall = |ability| {
            let mut g = chosen(ability);
            enclose(&mut g);
            g.civs = vec![civ(70.0, 70.0), civ(500.0, 500.0)];
            go(&mut g, &horde, false, 8.0);
            g.wall_hp.iter().sum::<f32>()
        };
        let (mended, plain) = (wall(Repair), wall(Budget));
        assert!(mended > plain, "{mended} against {plain}");

        for ability in [Militia, RadioTower] {
            let mut g = chosen(ability);
            enclose(&mut g);
            g.civs = (0..100).map(|i| civ(70.0 + (i % 10) as f32, 70.0 + (i / 10) as f32)).collect();
            g.initial_civs = 100;
            let crowd: Vec<P> = (0..600).map(|i| p(80.0 + (i % 80) as f32, 184.0 + (i / 80) as f32)).collect();
            g.start();
            crowd.iter().for_each(|&q| g.spawn_zombie(q));
            let mut armed = false;
            for _ in 0..(120.0 / DT) as usize {
                g.step();
                armed |= g.officers.iter().any(|o| o.station == loadout::MILITIA);
            }
            assert!(g.zones[0].breached, "the horde should get in");
            assert_eq!(armed, ability == Militia);
        }

        for ability in [Broadcast, RadioTower] {
            let mut g = chosen(ability);
            enclose(&mut g);
            g.add_gate(p(120.0, 180.0)).unwrap();
            g.civs = vec![civ(120.0, 420.0)];
            go(&mut g, &[p(560.0, 560.0)], true, 14.0);
            assert_eq!(g.inside[g.cell(g.civs[0].pos)] > 0, ability == Broadcast, "{ability:?}");
        }

        // A paratrooper with a zombie on top of them.
        for enclosed in [true, false] {
            let mut g = chosen(Medic);
            if enclosed {
                enclose(&mut g);
            }
            g.civs = vec![civ(500.0, 500.0)];
            g.officers.push(Officer { pos: p(150.0, 150.0), cooldown: 9.0, dead: false, station: 0, medic_used: false });
            go(&mut g, &[p(150.0, 150.0)], false, DT);
            assert_eq!(g.officers.len(), enclosed as usize);
        }

        for ability in [Airlift, Evacuate] {
            let mut g = chosen(ability);
            enclose(&mut g);
            g.civs = (0..12).map(|i| civ(70.0 + i as f32, 150.0)).collect();
            g.initial_civs = 12;
            go(&mut g, &[p(560.0, 560.0)], true, 1.0);
            assert_eq!(g.airlifted, 5, "{ability:?}");
        }

        for ability in [Police, RadioTower] {
            let mut g = chosen(ability);
            enclose(&mut g);
            g.civs = vec![civ(500.0, 500.0)];
            go(&mut g, &[p(560.0, 560.0)], true, 4.1);
            assert_eq!(g.officers.len(), if ability == Police { 2 } else { 0 });
        }

        // Our own mortar fires at zombies by the fuel store, which goes up.
        let mut m = tests::test_map();
        m.specials.push((0, Explosive));
        // A second roof, far enough off for a mortar's minimum range.
        let roof = vec![p(100.0, 340.0), p(130.0, 340.0), p(130.0, 370.0), p(100.0, 370.0)];
        m.buildings.push(crate::map::Building { height: 9.0, unknown: false, area: 900.0, center: p(115.0, 355.0), poly: roof });
        let mut g = Game::new(m, 0, 1);
        g.outbreaks.clear();
        (g.initial_civs, g.cash, g.tune.outside_delay) = (1, 10_000, 0.0);
        g.civs = vec![civ(500.0, 500.0)];
        g.place(Kind::Mortar, p(115.0, 355.0)).unwrap();
        go(&mut g, &[p(137.0, 115.0)], true, 15.0);
        assert!(g.specials[0].destroyed);
    }

    /// Every building ability that was crowded off the maps, on the maps themselves.
    #[test]
    fn crowded_out_abilities_work_on_the_real_maps() {
        use Ability::*;
        const CHECKED: [Ability; 6] = [Supply, CommandPost, Speed, Range, Airlift, Evacuate];
        let mut seen = [0; 6];
        for text in [include_str!("../maps/paris.map"), include_str!("../maps/helsinki.map"), include_str!("../maps/kotka.map")] {
            let map = Map::parse(text).unwrap();
            for stage in 1..=map.stages.len() {
                let base = Game::new_stage(map.clone(), 0, 7, stage);
                for (n, ability) in CHECKED.into_iter().enumerate() {
                    let Some(i) = base.specials.iter().position(|s| s.ability.class() == ability.class()) else { continue };
                    seen[n] += 1;
                    let mut g = base.clone();
                    g.set_ability(i, ability).unwrap();
                    let s = g.specials[i].clone();
                    g.specials[i].active = true;
                    match ability {
                        Speed | Range => {
                            let gun = Unit { kind: Kind::Sniper, pos: s.pos, building: Some(s.building), level: 0, base: 0, paid: 0, aim: 0.0, ammo: 0, reloads: 0, cooldown: 0.0, fuse: None, dead: false, kills: 0 };
                            let boosted = g.reach(&gun).unwrap().1;
                            assert!(g.roof_has(gun.building, ability));
                            g.specials[i].active = false;
                            let factor = boosted / g.reach(&gun).unwrap().1;
                            assert!((factor - if ability == Range { 1.4 } else { 1.0 }).abs() < 0.01, "{ability:?} {factor}");
                        }
                        Supply | CommandPost => assert!(g.bonus(ability, s.pos, 0.3, 0.15) >= 1.3, "{ability:?}"),
                        _ => {
                            // Someone in a safe zone beside the building is flown out.
                            let at = s.pos;
                            g.zones.push(Zone { poly: vec![p(at.x - 9.0, at.y - 9.0), p(at.x + 9.0, at.y - 9.0), p(at.x + 9.0, at.y + 9.0), p(at.x - 9.0, at.y + 9.0)], closed: true, level: 0, paid: 0, base: 0, breached: false, people: 0, land: 0.0 });
                            let c = g.cell(at);
                            g.inside[c] = g.zones.len() as u16;
                            g.civs = vec![civ(at.x, at.y)];
                            for _ in 0..20 {
                                g.run_specials();
                            }
                            assert_eq!(g.airlifted, 1, "{ability:?}");
                        }
                    }
                }
            }
        }
        // No map has a helipad or hangar, so there is no Airlift building to check.
        assert!(seen.iter().zip(CHECKED).all(|(&n, a)| (n > 0) == (a != Airlift)), "{seen:?}");
    }

    #[test]
    fn explosive_goes_off_half_a_second_after_a_blast() {
        let mut g = game(Ability::Explosive);
        g.civs = vec![civ(115.0, 200.0), civ(500.0, 500.0)];
        run(&mut g, 0.05);
        g.blasts.push(Blast { at: p(140.0, 115.0), radius: 20.0, damage: 1.0, delay: 0.0, hits_safe_zones: false, heavy: false, structure: 0.0, effect: Effect::Damage, unit: None, from: None });
        run(&mut g, 0.3);
        assert!(g.specials[0].destroyed && g.civs.len() == 2);
        run(&mut g, 0.4);
        assert_eq!(g.civs.len(), 1, "85 m from a 30 m wide station");
    }
}

#[cfg(test)]
mod bench {
    use super::*;

    /// `cargo test --release bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn step_time() {
        for (name, text) in [("helsinki", include_str!("../maps/helsinki.map")), ("kotka", include_str!("../maps/kotka.map"))] {
            for extra in [0usize, 5000, 20000] {
                let t = std::time::Instant::now();
                let mut g = Game::new(Map::parse(text).unwrap(), 6000, 7);
                let load = t.elapsed();
                g.start();
                for i in 0..extra {
                    let q = g.civs[(i * 7) % g.civs.len()].pos;
                    g.spawn_zombie(p(q.x + 60.0, q.y + 60.0));
                }
                g.zombies.retain(|z| g.terrain[((z.pos.y / CELL) as usize).min(g.gh - 1) * g.gw + ((z.pos.x / CELL) as usize).min(g.gw - 1)] == Terrain::Ground);
                let (mut total, mut worst, mut steps, mut peak) = (0.0, 0.0f64, 0, 0);
                while steps < 2400 && g.phase == Phase::Battle {
                    let t = std::time::Instant::now();
                    g.step();
                    g.fx.clear();
                    let ms = t.elapsed().as_secs_f64() * 1000.0;
                    total += ms;
                    worst = worst.max(ms);
                    steps += 1;
                    peak = peak.max(g.zombies.len());
                }
                println!("{name} +{extra}: load {load:?}, avg {:.2} ms, worst {worst:.1} ms, peak zombies {peak}, end t={:.0}s civs {} {:?}", total / steps as f64, g.time, g.civs.len(), g.phase);
            }
        }
    }
}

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

const RAYS: usize = 360;
const SIGHT_STEP: f32 = 10.0;

/// Which ground a fixed gun can see, one ray per degree.
pub struct Sight {
    from: P,
    len: usize,
    /// Empty on a flat map, where everything is seen.
    seen: Vec<bool>,
}

impl Sight {
    fn new(map: &Map, from: P, own: Option<usize>) -> Sight {
        let len = (map.w.hypot(map.h) / SIGHT_STEP) as usize + 2;
        let mut seen = Vec::new();
        if !map.elev.h.is_empty() {
            seen = vec![false; RAYS * len];
            let eye = map.ground(from) + own.map_or(0.0, |o| map.buildings[o].height) + 1.5;
            for ray in 0..RAYS {
                let (sin, cos) = (ray as f32 / RAYS as f32 * std::f32::consts::TAU).sin_cos();
                let mut horizon = f32::MIN;
                for i in 1..len {
                    let d = i as f32 * SIGHT_STEP;
                    let q = p(from.x + cos * d, from.y + sin * d);
                    if q.x < -SIGHT_STEP || q.y < -SIGHT_STEP || q.x > map.w + SIGHT_STEP || q.y > map.h + SIGHT_STEP {
                        break;
                    }
                    let ground = map.ground(q);
                    seen[ray * len + i] = (ground + 1.5 - eye) / d >= horizon;
                    horizon = horizon.max((ground - eye) / d);
                }
            }
        }
        Sight { from, len, seen }
    }

    pub fn sees(&self, q: P) -> bool {
        let i = (q.dist(self.from) / SIGHT_STEP).round() as usize;
        if self.seen.is_empty() || i == 0 {
            return true;
        }
        let turn = (q.y - self.from.y).atan2(q.x - self.from.x) / std::f32::consts::TAU;
        let ray = (turn.rem_euclid(1.0) * RAYS as f32).round() as usize % RAYS;
        i < self.len && self.seen[ray * self.len + i]
    }
}

#[cfg(test)]
mod height_tests {
    use super::*;

    /// A 50 m ridge in the middle of a 600 by 300 m map, with a tall block in front of it.
    fn game() -> Game {
        let mut map = Map::parse("zmap 1\nsize 600 300\nB 20 40 140 60 140 60 160 40 160\nB 30 190 20 210 20 210 80 190 80\n").unwrap();
        map.add_elev("zelev 1\ncredit X\nsize 600 300\ngrid 5 1\n0 0 50 0 0\n").unwrap();
        Game::new(map, 0, 1)
    }

    #[test]
    fn roof_height_adds_reach() {
        let g = game();
        let gun = |kind| Unit { kind, pos: p(50.0, 150.0), building: Some(0), level: 0, base: 0, paid: 0, aim: 0.0, ammo: 0, reloads: 0, cooldown: 0.0, fuse: None, dead: false, kills: 0 };
        for (kind, per_metre) in [(Kind::Sniper, 4.7), (Kind::Mortar, 2.0), (Kind::FireMortar, 2.0), (Kind::GasMortar, 2.0)] {
            let reach = g.reach(&gun(kind)).unwrap().1;
            assert!((reach - g.tune.weapons[kind as usize].range - 20.0 * per_metre).abs() < 0.01, "{}", kind.name());
        }
    }

    #[test]
    fn hills_block_direct_fire_but_buildings_do_not() {
        let mut g = game();
        let (near, over) = (p(100.0, 50.0), p(500.0, 50.0));
        // A 30 m building stands between `near` and x = 250; nothing but the ridge hides `over`.
        assert!(g.line_of_sight(near, p(240.0, 50.0), None) && g.sight(near, None).sees(p(240.0, 50.0)));
        assert!(!g.line_of_sight(near, over, None), "ridge between");
        assert!(!g.sight(near, None).sees(over));
        // Tank shells pick only what the tank sees; arcing fire picks anything.
        g.spawn_zombie(over);
        g.index_zombies();
        assert!(g.area_target(near, 0.0, 600.0, true).is_none());
        assert!(g.area_target(near, 0.0, 600.0, false).is_some());
    }
}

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
mod paris_river {
    use super::*;

    #[test]
    fn seine_is_only_crossed_by_its_bridges() {
        let mut g = Game::new_stage(Map::parse(include_str!("../maps/paris.map")).unwrap(), 0, 7, 3);
        let find = |g: &Game, q: P| (0..g.terrain.len()).filter(|&c| g.walkable(c)).min_by(|&a, &b| g.center(a).dist(q).total_cmp(&g.center(b).dist(q))).unwrap();
        let (north, south) = (find(&g, p(1465.0, 300.0)), find(&g, p(1100.0, 1300.0)));
        let mut field = vec![UNREACHED; g.terrain.len()];
        g.flood(&mut field, std::iter::once(north), UNREACHED - 1, |g, _, b| g.walkable(b));
        assert!(field[south] != UNREACHED);
        for i in 0..g.bridges.len() {
            g.collapse(i);
        }
        g.flood(&mut field, std::iter::once(north), UNREACHED - 1, |g, _, b| g.walkable(b));
        assert!(field[south] == UNREACHED);
    }
}

#[cfg(test)]
mod stage_and_tuning_tests {
    use super::*;

    fn civ(x: f32, y: f32) -> Civ {
        Civ { pos: p(x, y), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }
    }

    fn still() -> Game {
        let mut g = Game::new(tests::test_map(), 0, 3);
        g.outbreaks.clear();
        (g.tune.zombie_speed_min, g.tune.zombie_speed_max) = (0.0, 0.0);
        g.civs = vec![civ(500.0, 500.0)];
        g.initial_civs = 1;
        g
    }

    #[test]
    fn tuning_applies() {
        let mut g = Game::new(tests::test_map(), 500, 1);
        let cash = g.cash;
        (g.tune.cash_multiplier, g.tune.skill_points, g.tune.outbreak_size) = (2.0, 7, 4);
        g.apply_tuning();
        assert_eq!((g.cash, g.sp), (cash * 2, 9));
        g.refund_all();
        assert_eq!(g.cash, cash * 2);
        // Stage 1 opens smaller, so the full size is checked on a later one.
        g.stage = 2;
        g.start();
        assert_eq!(g.zombies.len(), 4 * g.outbreaks.len());
        (g.tune.zombie_speed_min, g.tune.zombie_speed_max) = (5.0, 5.0);
        (g.tune.zombie_hp_delay, g.tune.zombie_hp_per_minute) = (0.0, 6000.0);
        g.step();
        assert!(g.zombies.iter().all(|z| z.speed == 5.0));
        assert!(g.zombie_hp() > 1.0);
    }

    #[test]
    fn a_completed_mosh_pit_mutates_and_zero_interval_turns_it_off() {
        for (interval, mutants) in [(15.0, true), (0.0, false)] {
            let mut g = still();
            (g.tune.mosh_from_stage, g.tune.mosh_interval) = (1, interval);
            g.start();
            for i in 0..60 {
                g.spawn_zombie(p(100.0 + (i % 10) as f32, 300.0 + (i / 10) as f32));
            }
            for _ in 0..(26.0 / DT) as usize {
                g.step();
            }
            let n = g.zombies.iter().filter(|z| z.kind != Mutant::Plain).count();
            assert_eq!(n > 40, mutants, "{n}");
        }
    }

    #[test]
    fn shields_block_and_explosives_crack_walls() {
        let mut g = still();
        g.add_wall(vec![p(60.0, 300.0), p(120.0, 300.0), p(120.0, 360.0), p(60.0, 360.0)], true).unwrap();
        g.start();
        g.spawn_zombie(p(57.0, 330.0));
        g.zombies[0].kind = Mutant::Shielded;
        assert_eq!(g.vs_shield(&g.zombies[0], 5.0), 2.0);
        g.zombies[0].kind = Mutant::Explosive;
        let full: f32 = g.wall_hp.iter().sum();
        g.run_explosive();
        assert!(g.zombies.is_empty() && g.wall_hp.iter().sum::<f32>() < full);
    }

    #[test]
    fn swimmers_cross_the_river_without_the_bridge() {
        let mut g = Game::new(tests::test_map(), 0, 1);
        g.outbreaks.clear();
        g.civs = vec![civ(500.0, 100.0)];
        g.initial_civs = 1;
        g.start();
        g.collapse(0);
        g.spawn_zombie(p(200.0, 100.0));
        g.zombies[0].kind = Mutant::Swimmer;
        for _ in 0..1200 {
            g.step();
        }
        assert!(g.civs.is_empty());
    }

    #[test]
    fn stages_grow_and_carry_over() {
        let mut m = tests::test_map();
        m.stages.push(vec![p(0.0, 0.0), p(280.0, 0.0), p(200.0, 600.0), p(0.0, 600.0)]);
        let mut g = Game::new(m, 100, 1);
        assert!(!g.playable(g.cell(p(500.0, 100.0))) && g.civs.iter().all(|c| g.playable(g.cell(c.pos))));
        assert!(g.add_wall(vec![p(400.0, 100.0), p(460.0, 100.0), p(460.0, 160.0)], true).is_err());
        g.add_wall(vec![p(60.0, 60.0), p(180.0, 60.0), p(180.0, 180.0), p(60.0, 180.0)], true).unwrap();
        g.add_gate(p(120.0, 180.0)).unwrap();
        g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
        g.units[0].kills = 5;
        assert!(g.strike_risk(p(60.0, 120.0), 10.0).0 && g.strike_risk(p(115.0, 115.0), 10.0).1);
        assert_eq!(g.strike_risk(p(250.0, 500.0), 10.0), (false, false));
        let next = g.next_stage().unwrap();
        assert_eq!(next.units[0].kills, 0);
        assert_eq!((next.stage, next.zones.len(), next.gates.len(), next.units.len(), next.max_zones()), (2, 1, 1, 1, MAX_ZONES + 1));
        assert!(next.civs.len() > 200 && next.next_stage().is_none());
        assert_eq!(next.cash, g.cash + starting_cash(next.initial_civs, &next.tune));
        let mut all = next.clone();
        all.refund_all();
        assert!(all.cash > next.cash && all.zones.is_empty());
    }

    #[test]
    fn real_maps_have_three_nested_stages() {
        for text in [include_str!("../maps/paris.map"), include_str!("../maps/helsinki.map"), include_str!("../maps/paris-north.map")] {
            let mut g = Game::new(Map::parse(text).unwrap(), 2000, 7);
            assert_eq!(g.stage_count(), 3);
            loop {
                assert!(g.civs.len() >= 2000 && g.outbreaks.len() == 3);
                let Some(next) = g.next_stage() else { break };
                assert!((0..g.terrain.len()).all(|c| !g.playable(c) || next.playable(c)), "stage {} contains {}", next.stage, g.stage);
                assert!(next.initial_civs > g.initial_civs);
                g = next;
            }
        }
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;

    /// docs/BLIND_SPOTS.md: minimum ranges, the re-aim blackout, the start delay, bolts and buildings.
    #[test]
    fn blind_spots_and_blackouts() {
        let t = Tuning::default();
        for (kind, min) in [(Kind::Howitzer, 500.0), (Kind::Mlrs, 200.0), (Kind::Mortar, 160.0), (Kind::FireMortar, 160.0), (Kind::GasMortar, 160.0), (Kind::Sniper, 50.0), (Kind::Turret, 0.0), (Kind::Garrison, 0.0)] {
            assert_eq!(t.weapons[kind as usize].min_range, min, "{}", kind.name());
        }
        assert_eq!((t.vehicles[VKind::Battleship as usize].min_range, t.vehicles[VKind::Battleship as usize].range), (200.0, 1400.0));

        // A 20 m roof with the gun, and a house across the line east of it.
        let map = Map::parse("zmap 1\nname T\nsize 600 600\nB 20 100 100 130 100 130 130 100 130\nB 9 180 90 200 90 200 140 180 140\n").unwrap();
        let setup = |kind| {
            let mut g = Game::new(map.clone(), 0, 1);
            g.outbreaks.clear();
            (g.initial_civs, g.cash) = (1, 10_000);
            g.civs = vec![civ(500.0, 500.0)];
            g.place(kind, p(115.0, 115.0)).unwrap();
            g.units[0].aim = 0.0;
            g
        };
        let target = |g: &mut Game, at: P| {
            g.spawn_zombie(at);
            let z = g.zombies.last_mut().unwrap();
            (z.stun, z.damage) = (1e9, -1e9);
        };
        let used = |g: &mut Game, seconds: f32| {
            let before = g.units[0].ammo;
            for _ in 0..(seconds / DT).round() as usize {
                g.step();
            }
            before - g.units[0].ammo
        };

        // The sniper's blind spot is 50 m plus the roof height.
        for (distance, shoots) in [(65.0, false), (75.0, true)] {
            let mut g = setup(Kind::Sniper);
            g.tune.outside_delay = 0.0;
            g.start();
            target(&mut g, p(115.0 - distance, 115.0));
            g.units[0].aim = std::f32::consts::PI;
            assert_eq!(used(&mut g, 3.0) > 0, shoots, "{distance}");
        }

        // 12 s before the first shot outside a safe zone, then 7 s more after turning.
        let mut g = setup(Kind::Sniper);
        g.start();
        target(&mut g, p(115.0, 300.0));
        g.aim(0, std::f32::consts::FRAC_PI_2);
        assert_eq!(used(&mut g, 11.8), 0);
        assert!(used(&mut g, 1.0) > 0);
        g.aim(0, std::f32::consts::FRAC_PI_2 + 0.01);
        assert_eq!(used(&mut g, 6.8), 0);
        assert!(used(&mut g, 1.0) > 0);

        // The house stops a rail bolt but not a sniper.
        for (kind, shoots) in [(Kind::Sniper, true), (Kind::Railgun, false)] {
            let mut g = setup(kind);
            g.tune.outside_delay = 0.0;
            g.start();
            target(&mut g, p(300.0, 115.0));
            // The rail gun's one bolt is back as soon as it starts reloading: look early.
            assert_eq!(used(&mut g, 0.5) > 0, shoots, "{}", kind.name());
        }
        // It still picks a zombie in the clear past a crowd it cannot reach.
        let mut g = setup(Kind::Railgun);
        g.tune.outside_delay = 0.0;
        g.start();
        (0..20).for_each(|_| target(&mut g, p(210.0, 115.0)));
        target(&mut g, p(160.0, 115.0));
        assert!(used(&mut g, 0.5) > 0);
    }

    /// `cargo test --release bolt_cost -- --ignored --nocapture`: every candidate blocked, far down the street.
    #[test]
    #[ignore]
    fn bolt_cost() {
        let g = Game::new(Map::parse(include_str!("../maps/paris.map")).unwrap(), 0, 7);
        let t = std::time::Instant::now();
        let clear = (0..10_000).filter(|i| g.bolt_clear(p(1400.0, 800.0), p(1800.0, 700.0 + (*i % 200) as f32), None)).count();
        println!("10000 rail checks of 420 m: {:?}, {clear} clear", t.elapsed());
    }

    fn sq(x: f32, y: f32, s: f32) -> Vec<P> {
        vec![p(x, y), p(x + s, y), p(x + s, y + s), p(x, y + s)]
    }

    fn civ(x: f32, y: f32) -> Civ {
        Civ { pos: p(x, y), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }
    }

    fn base() -> Game {
        let mut g = Game::new(tests::test_map(), 0, 1);
        g.outbreaks.clear();
        (g.initial_civs, g.cash) = (1, 100_000);
        g
    }

    /// Battle with a stunned zombie in a corner, so nothing ends the game.
    fn begin(g: &mut Game) {
        g.start();
        g.spawn_zombie(p(20.0, 20.0));
        g.zombies[0].stun = 1e9;
    }

    #[test]
    fn bitten_in_a_gate_rises_outside_the_wall() {
        let mut g = base();
        g.add_wall(sq(400.0, 300.0, 60.0), true).unwrap();
        g.add_gate(p(400.0, 330.0)).unwrap();
        g.spawn_zombie(g.gates[0].at);
        let c = g.cell(g.zombies[0].pos);
        assert!(g.walkable(c) && g.inside[c] == 0);
    }

    #[test]
    fn swimmers_attack_a_walled_city_from_the_water() {
        let mut g = base();
        // West wall stands in the river, so it can only be bitten from the water.
        g.add_wall(vec![p(318.0, 400.0), p(390.0, 400.0), p(390.0, 460.0), p(318.0, 460.0)], true).unwrap();
        g.civs = vec![civ(350.0, 430.0)];
        // They stay put, so the west wall is the way in.
        g.tune.civ_calm_speed = 0.0;
        g.start();
        g.collapse(0);
        g.spawn_zombie(p(200.0, 430.0));
        g.zombies[0].kind = Mutant::Swimmer;
        g.tune.die_out_count = 0;
        for _ in 0..(150.0 / DT) as usize {
            g.step();
        }
        assert!(g.zones[0].breached && g.civs.is_empty());
    }

    #[test]
    fn castle_zones_let_people_fall_back() {
        let mut g = base();
        g.add_wall(sq(400.0, 300.0, 120.0), true).unwrap();
        g.add_wall(sq(440.0, 340.0, 40.0), true).unwrap();
        g.add_gate(p(440.0, 360.0)).unwrap();
        assert!((g.coverage() * g.walkable_land - 14_400.0).abs() < 800.0, "nested land counts once");
        g.civs = vec![civ(420.0, 360.0)];
        begin(&mut g);
        let c = (0..g.wall_hp.len()).find(|&c| g.wall_hp[c] > 0.0 && g.wall_zone[c] == 0).unwrap();
        g.breach(c);
        g.walls_changed();
        for _ in 0..600 {
            g.step();
        }
        assert_eq!(g.inside[g.cell(g.civs[0].pos)], 2);
    }

    #[test]
    fn nobody_waits_in_a_standalone_gate() {
        let mut g = base();
        g.add_wall(vec![p(450.0, 300.0), p(450.0, 400.0)], false).unwrap();
        g.add_gate(p(450.0, 350.0)).unwrap();
        g.civs = vec![civ(480.0, 350.0)];
        begin(&mut g);
        for _ in 0..600 {
            g.step();
        }
        assert!(!g.gate[g.cell(g.civs[0].pos)]);
    }

    #[test]
    fn hp_is_not_rounded_down() {
        let mut g = base();
        g.time = 145.0;
        assert!((g.zombie_hp() - 5.25).abs() < 1e-4);
    }

    #[test]
    fn blasts_use_their_structure_damage() {
        let mut g = base();
        g.add_wall(sq(150.0, 90.0, 60.0), true).unwrap();
        g.civs = vec![civ(500.0, 500.0)];
        begin(&mut g);
        let c = g.cell(p(150.0, 120.0));
        g.index_zombies();
        g.blasts.push(Blast { at: p(140.0, 115.0), radius: 20.0, damage: 1.0, delay: 0.0, hits_safe_zones: false, heavy: true, structure: 100.0, effect: Effect::Damage, unit: None, from: None });
        g.explode();
        assert_eq!(g.wall_hp[c], 1100.0);
        g.phase = Phase::Planning;
        g.place(Kind::C4, p(500.0, 100.0)).unwrap();
        (g.phase, g.time) = (Phase::Battle, 20.0);
        g.detonate_c4().unwrap();
        assert_eq!((g.blasts[0].radius, g.blasts[0].damage), (160.0, 200.0));
    }

    #[test]
    fn touching_zones_share_wall_slot_and_breach() {
        let mut g = base();
        let a = g.cash;
        g.add_wall(sq(400.0, 300.0, 60.0), true).unwrap();
        let b = g.cash;
        g.add_wall(sq(460.0, 300.0, 60.0), true).unwrap();
        assert!(b - g.cash < a - b - 30, "{} then {}", a - b, b - g.cash);
        assert_eq!(g.zone_count(), 1);
        let mut broken = g.clone();
        broken.start();
        let c = broken.cell(p(460.0, 330.0));
        broken.breach(c);
        assert!(broken.zones[0].breached && broken.zones[1].breached);
        // Refunding the first leaves the second at its stand-alone price.
        g.refund(p(400.0, 330.0)).unwrap();
        assert_eq!(a - g.cash, a - b);
    }

    #[test]
    fn coverage_cap_and_badges_follow_the_stage() {
        let mut g = base();
        assert_eq!(g.max_coverage(), 0.30);
        g.walkable_land = 159e6;
        assert!((g.max_coverage() - 0.12).abs() < 1e-6);
        assert_eq!((stage_badge(8.0, 1), stage_badge(8.0, 2), stage_badge(72.0, 9)), ("Silver", "Bronze", "Ruby"));
    }

    #[test]
    fn wall_upgrades_cost_the_same_each_level() {
        let mut g = base();
        g.add_wall(sq(400.0, 300.0, 60.0), true).unwrap();
        let costs: Vec<i32> = (0..3)
            .map(|_| {
                let c = g.cash;
                g.upgrade(p(400.0, 330.0)).unwrap();
                c - g.cash
            })
            .collect();
        assert_eq!(costs, [g.zones[0].base / 2; 3]);
    }

    #[test]
    fn short_walls_take_no_gate() {
        let mut g = base();
        g.add_wall(vec![p(450.0, 300.0), p(450.0, 315.0)], false).unwrap();
        assert!(g.add_gate(p(450.0, 308.0)).is_err());
    }

}

#[cfg(test)]
mod horde_bench {
    use super::*;

    /// `cargo test --release horde_time -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn horde_time() {
        let mut map = Map::parse(include_str!("../maps/paris.map")).unwrap();
        // ELEV=0 times the flat map.
        if std::env::var("ELEV").as_deref() != Ok("0") {
            map.add_elev(include_str!("../maps/paris.elev")).unwrap();
        }
        let last = map.stages.len() + 1;
        let mut g = Game::new_stage(map, 6000, 7, last.min(3));
        g.randomize_outbreaks(5);
        let count = g.outbreaks.len();
        g.start();
        let (mut total, mut worst, mut steps) = (0.0, 0.0f64, 0);
        while steps < 1200 && g.phase == Phase::Battle {
            let t = std::time::Instant::now();
            g.step();
            g.fx.clear();
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            total += ms;
            worst = worst.max(ms);
            steps += 1;
        }
        println!("paris stage {}: {count} hordes, {} people at start, avg {:.2} ms, worst {worst:.1} ms over {steps} steps", g.stage, g.initial_civs, total / steps as f64);
    }
}

#[cfg(test)]
mod behaviour_tests {
    use super::*;

    fn civ(x: f32, y: f32) -> Civ {
        Civ { pos: p(x, y), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }
    }

    /// An empty test map with one civilian far off and no die-out.
    fn quiet() -> Game {
        let mut g = Game::new(tests::test_map(), 0, 3);
        g.outbreaks.clear();
        (g.tune.die_out_count, g.cash) = (0, 100_000);
        g.civs = vec![civ(500.0, 500.0)];
        g.initial_civs = 1;
        g
    }

    fn run(g: &mut Game, secs: f32) {
        for _ in 0..(secs / DT) as usize {
            g.step();
        }
    }

    #[test]
    fn the_bitten_fall_and_rise_later() {
        let mut g = quiet();
        g.civs.push(civ(100.0, 500.0));
        g.initial_civs = 2;
        g.start();
        g.tune.zombie_speed_min = 0.0;
        g.tune.zombie_speed_max = 0.0;
        g.spawn_zombie(p(100.0, 500.0));
        run(&mut g, 0.1);
        assert_eq!((g.civs.len(), g.zombies.len(), g.rising.len()), (1, 1, 1));
        run(&mut g, 1.5);
        assert_eq!((g.zombies.len(), g.rising.len()), (2, 0));
    }

    #[test]
    fn all_hordes_appear_at_once() {
        let mut g = quiet();
        g.outbreaks = vec![p(100.0, 100.0), p(100.0, 500.0), p(200.0, 300.0)];
        g.start();
        let horde = (g.tune.outbreak_size as f32 * FIRST_STAGE_HORDE).ceil() as usize;
        assert_eq!((g.zombies.len(), g.rising.len()), (3 * horde, 0));
    }

    #[test]
    fn less_than_five_percent_outside_is_enclosed() {
        assert!(Game::enclosed(96, 100) && !Game::enclosed(95, 100) && Game::enclosed(8, 8) && !Game::enclosed(7, 8));
        assert_eq!(starting_cash(28_000, &Tuning::default()), 2753);
    }

    #[test]
    fn danger_further_off_is_walked_away_from_and_fire_panics() {
        let mut g = quiet();
        g.civs = vec![civ(100.0, 300.0)];
        g.start();
        g.spawn_zombie(p(160.0, 300.0));
        g.zombies[0].stun = 1e9;
        run(&mut g, 4.0);
        assert!(g.civs[0].pos.x < 95.0 && g.civs[0].panic == 0.0, "{}", g.civs[0].pos.x);
        // Kept alive out of the way: with no zombies left the battle is over.
        g.zombies[0].pos = p(20.0, 20.0);
        let at = p(g.civs[0].pos.x + 30.0, 300.0);
        g.hazards.push(Hazard { wild: false, at, radius: 10.0, left: 5.0, effect: Effect::Fire(1.0, 5.0) });
        let from = g.civs[0].pos.x;
        run(&mut g, 2.0);
        assert!(g.civs[0].panic > 0.0 && g.civs[0].pos.x < from - 8.0);
    }

    /// Fleeing into their own zone's wall, people make for its gate.
    #[test]
    fn a_wall_in_the_way_sends_the_fleeing_to_a_gate() {
        let mut g = quiet();
        g.add_wall(vec![p(130.0, 250.0), p(230.0, 250.0), p(230.0, 350.0), p(130.0, 350.0)], true).unwrap();
        g.add_gate(p(180.0, 350.0)).unwrap();
        g.civs = vec![civ(120.0, 300.0)];
        g.start();
        // West of them, so they run east, into the wall.
        g.spawn_zombie(p(95.0, 300.0));
        g.zombies[0].stun = 1e9;
        run(&mut g, 20.0);
        assert!(g.sheltered(g.civs[0].pos), "{:?}", (g.civs[0].pos.x, g.civs[0].pos.y));
    }

    #[test]
    fn people_walking_in_at_a_gate_move_on_inside() {
        let mut g = quiet();
        g.add_wall(vec![p(420.0, 250.0), p(540.0, 250.0), p(540.0, 350.0), p(420.0, 350.0)], true).unwrap();
        g.add_gate(p(420.0, 300.0)).unwrap();
        g.civs = (0..100).map(|i| Civ { off: p(i as f32 / 100.0 - 0.5, 0.0), ..civ(380.0 + (i % 10) as f32, 295.0 + (i / 10) as f32) }).collect();
        g.initial_civs = 100;
        g.start();
        g.spawn_zombie(p(20.0, 20.0));
        g.zombies[0].stun = 1e9;
        run(&mut g, 60.0);
        let inside = g.civs.iter().filter(|c| g.sheltered(c.pos)).count();
        let near = g.civs.iter().filter(|c| g.sheltered(c.pos) && c.pos.dist(p(420.0, 300.0)) < 9.0).count();
        assert!(inside == 100 && near < 25, "{inside} in, {near} by the gate");
    }

    #[test]
    fn gates_say_why_not_and_snap_and_zones_may_not_cross() {
        let mut g = quiet();
        assert_eq!(g.add_wall(vec![p(10.0, 10.0), p(100.0, 100.0), p(100.0, 10.0), p(10.0, 100.0)], true), Err("The sides cross"));
        // The test map's building is 100..130 square; this wall's west side runs through it.
        g.add_wall(vec![p(115.0, 40.0), p(215.0, 40.0), p(215.0, 190.0), p(115.0, 190.0)], true).unwrap();
        assert_eq!(g.gate_spot(p(115.0, 115.0)), Err("This part runs through a building"));
        let at = p(115.0, 130.0);
        let snapped = g.gate_snap(at);
        assert!(g.gate_spot(at).is_err() && g.gate_spot(snapped).is_ok() && snapped.dist(at) <= 15.0);
    }

    #[test]
    fn the_die_out_counts_down() {
        let mut g = quiet();
        g.tune.die_out_count = 100;
        g.start();
        g.spawn_zombie(p(20.0, 20.0));
        g.zombies[0].stun = 1e9;
        run(&mut g, 10.0);
        assert_eq!(g.dying_in(), None, "not during the opening");
        run(&mut g, 30.0);
        assert!(matches!(g.dying_in(), Some(19..=21)), "{:?}", g.dying_in());
    }
}

#[cfg(test)]
mod cover_tests {
    use super::*;

    #[test]
    fn a_building_half_in_a_zone_is_partly_covered() {
        let square = [p(0.0, 0.0), p(12.0, 0.0), p(12.0, 12.0), p(0.0, 12.0)];
        let pts = Game::outline(&square);
        let zone = [p(-1.0, -1.0), p(6.5, -1.0), p(6.5, 13.0), p(-1.0, 13.0)];
        let inside = Game::covered(&pts, [&zone[..]].into_iter()).iter().filter(|&&x| x).count();
        assert!(inside > 0 && inside < pts.len());
        assert!((35..=65).contains(&Game::percent_out(inside, pts.len())));
    }
}
