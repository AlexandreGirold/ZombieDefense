//! Every number the player can change from the in-game control panel lives here.
//! The simulation reads them as `self.tune.<field>`.

/// Most people on a first stage (crowds and hordes are 22% under the brief's Paris: the owner found it lagging). The crowd sets how big the horde gets.
pub const STAGE_ONE_PEOPLE_MAX: usize = 41_000;
/// Most on a first stage over 1 km2.
pub const OPEN_STAGE_ONE_PEOPLE: usize = 20_000;
/// What later stages' crowds level off towards.
pub const LATER_PEOPLE_LEVEL: f64 = 168_000.0;
/// No stage holds more: beyond this the biggest stages of all of Paris stop running smoothly.
pub const MOST_PEOPLE: usize = 136_000;
/// Each outbreak is this many zombies bigger per stage after the first (on top of `outbreak_size`).
pub const HORDE_PER_STAGE: u32 = 31;

/// One vehicle's numbers. A field a vehicle has no use for stays 0.
#[derive(Clone, Copy, Debug)]
pub struct VStats {
    /// Skill points; cash for the battleship.
    pub cost: u32,
    pub speed: f32,
    pub damage: f32,
    /// Shots (gunship: salvos) per second.
    pub rate: f32,
    pub min_range: f32,
    /// Weapon reach; bus: pickup radius; medivac: how far it lures people.
    pub range: f32,
    /// Rounds per load (gunship: missiles per salvo); bus and medivac: seats.
    pub ammo: u32,
    /// Seconds to rearm; bus and medivac: longest wait while loading.
    pub rearm: f32,
    pub blast: f32,
}

const fn v(cost: u32, speed: f32, damage: f32, rate: f32, min_range: f32, range: f32, ammo: u32, rearm: f32, blast: f32) -> VStats {
    VStats { cost, speed, damage, rate, min_range, range, ammo, rearm, blast }
}

#[derive(Clone, Debug)]
pub struct Tuning {
    // Zombie movement and health
    pub zombie_speed_min: f32,
    pub zombie_speed_max: f32,
    pub zombie_hp_delay: f32,
    pub zombie_hp_per_minute: f32,
    pub zombie_hp_max: f32,
    pub bite_wall_dps: f32,
    pub outbreak_size: u32,
    /// Seconds a bitten person lies before rising as a zombie.
    pub turn_delay: f32,
    /// Stragglers die out once this few are left and nobody has been bitten for `die_out_wait` seconds. 0 turns it off.
    pub die_out_count: u32,
    pub die_out_wait: f32,
    /// 1 shows where the outbreaks will start while planning, 0 keeps it secret.
    pub show_outbreaks: u32,
    /// Outbreaks start at least this share of the stage's shorter side away from its edge.
    pub outbreak_edge_margin: f32,
    /// Separate hordes per square kilometre of stage, and the fewest there can be.
    pub outbreaks_per_km2: f32,
    pub outbreaks_min: u32,
    /// Area weapons: extra weight for targets near a safe zone, and how much luck decides.
    pub target_zone_weight: f32,
    pub target_randomness: f32,
    /// Metres per second; shells land where they were aimed, so slow ones can miss.
    pub mortar_shell_speed: f32,
    // Civilians
    pub civ_calm_speed: f32,
    pub civ_panic_speed: f32,
    pub civ_panic_radius: f32,
    /// Longest freeze before running, seconds.
    pub civ_reaction: f32,
    // Zombie behaviour
    pub zombie_sight: f32,
    pub zombie_wander: f32,
    /// How much longer (metres) a way looks when a zombie must chew through a gate or a wall.
    pub zombie_gate_cost: f32,
    pub zombie_wall_cost: f32,
    // Mutations: share of mutants per type, 0 disables a type
    pub explosive_share: f32,
    pub shielded_share: f32,
    pub swimmer_share: f32,
    /// Share of a finished mosh pit that merges into giants, ten to one.
    pub giant_share: f32,
    pub mutant_hp_multiplier: f32,
    pub shield_block: f32,
    /// Seconds between mosh pits, 0 turns them off; first stage that has them.
    pub mosh_interval: f32,
    pub mosh_from_stage: u32,
    /// A gate or wall at or below this share of its health is flagged with a red circle.
    pub wall_warning: f32,
    /// Extra wait before the first shot for guns outside a populated safe zone, seconds.
    pub outside_delay: f32,
    /// One row per weapon: `sim::Kind as usize`, then the rows named below.
    pub weapons: [Weapon; 23],
    // Economy
    pub cash_multiplier: f32,
    /// Stage grant: `cash_base + cash_crowd * people / (people + cash_half)`.
    pub cash_base: u32,
    pub cash_crowd: u32,
    pub cash_half: u32,
    pub skill_points: u32,
    /// In `VKind` order: helicopter, APC, tank, gunship, bulldozer, bus, medivac, battleship.
    pub vehicles: [VStats; 8],
    pub heli_guard_near: f32,
    pub heli_guard_far: f32,
    pub guard_radius: f32,
    pub patrol_radius: f32,
    pub crush_radius: f32,
    pub gunship_orbit: f32,
    pub gunship_station: f32,
    pub transport_ready: f32,
    pub transport_arrival: f32,
    pub medivac_pickup: f32,
    /// Extra cash for each further battleship.
    pub battleship_step: f32,
    /// Seconds between a foot soldier's shots: police, militia, paratroopers, Seek & Destroy.
    pub officer_reload: f32,
    /// Share of the card waits and arrival times that applies.
    pub card_waits: f32,
    /// Seconds between officers leaving a police station, and the most it has out.
    pub police_period: f32,
    pub police_cap: usize,
    /// Officers per paratrooper level.
    pub para_officers: u32,
    pub para_range: f32,
    pub para_damage: f32,
    /// Spare loads the helicopter carries, and seconds to swap one in.
    pub heli_reloads: u32,
    pub heli_reload: f32,
    pub tank_shell_speed: f32,
    pub gunship_shell_speed: f32,
    pub ship_shell_speed: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            zombie_speed_min: 14.0,
            zombie_speed_max: 38.0,
            zombie_hp_delay: 60.0,
            zombie_hp_per_minute: 3.0,
            zombie_hp_max: 30.0,
            bite_wall_dps: 8.0,
            outbreak_size: 155,
            turn_delay: 0.0,
            die_out_count: 100,
            die_out_wait: 60.0,
            show_outbreaks: 0,
            outbreak_edge_margin: 0.2,
            outbreaks_per_km2: 3.0,
            outbreaks_min: 3,
            target_zone_weight: 1.0,
            target_randomness: 0.5,
            mortar_shell_speed: 200.0,
            civ_calm_speed: 3.0,
            civ_panic_speed: 13.0,
            civ_panic_radius: 40.0,
            civ_reaction: 0.4,
            zombie_sight: 40.0,
            zombie_wander: 0.35,
            zombie_gate_cost: 30.0,
            zombie_wall_cost: 200.0,
            explosive_share: 0.4,
            shielded_share: 0.2,
            swimmer_share: 0.4,
            giant_share: 0.2,
            mutant_hp_multiplier: 3.0,
            shield_block: 3.0,
            mosh_interval: 15.0,
            mosh_from_stage: 2,
            wall_warning: 0.25,
            outside_delay: 12.0,
            weapons: WEAPONS,
            cash_multiplier: 1.0,
            cash_base: 800,
            cash_crowd: 3000,
            cash_half: 15_000,
            skill_points: 0,
            vehicles: [
                //cost speed damage rate  min  range  ammo rearm blast
                v(2, 60.0, 10.0, 50.0, 0.0, 150.0, 200, 30.0, 0.0),
                v(3, 45.0, 10.0, 1.0 / 0.15, 0.0, 160.0, 100, 10.0, 0.0),
                v(2, 30.0, 60.0, 0.5, 30.0, 220.0, 12, 15.0, 30.0),
                v(3, 80.0, 60.0, 1.0 / 6.0, 0.0, 390.0, 12, 30.0, 35.0),
                v(3, 30.0, 0.0, 0.0, 0.0, 0.0, 0, 0.0, 0.0),
                v(3, 60.0, 0.0, 0.0, 0.0, 15.0, 400, 15.0, 0.0),
                v(3, 180.0, 0.0, 0.0, 0.0, 120.0, 200, 10.0, 0.0),
                v(750, 0.0, 10.0, 2.0, 200.0, 1400.0, 12, 10.0, 50.0),
            ],
            heli_guard_near: 560.0,
            heli_guard_far: 2400.0,
            guard_radius: 300.0,
            patrol_radius: 150.0,
            crush_radius: 2.5,
            gunship_orbit: 390.0,
            gunship_station: 60.0,
            transport_ready: 5.0,
            transport_arrival: 5.0,
            medivac_pickup: 60.0,
            battleship_step: 550.0,
            officer_reload: 0.25,
            // Off in tests, which call cards at once.
            card_waits: if cfg!(test) { 0.0 } else { 1.0 },
            police_period: 2.0,
            police_cap: 100,
            para_officers: 20,
            para_range: 120.0,
            para_damage: 5.0,
            heli_reloads: 3,
            heli_reload: 3.0,
            tank_shell_speed: 250.0,
            gunship_shell_speed: 250.0,
            ship_shell_speed: 350.0,
        }
    }
}

/// Figures from docs/WEAPONS.md (rest from SPEC.md). Unused figures are 0.
#[derive(Clone, Copy, Debug)]
pub struct Weapon {
    /// Cash, or SP for a card.
    pub cost: u32,
    /// Per hit; per second for fire.
    pub damage: f32,
    pub radius: f32,
    /// Rounds at level 1; bombs or charges for a card.
    pub magazine: u32,
    /// Reload seconds for guns; fuse or arrival delay for everything else.
    pub reload: f32,
    /// Reloads allowed outside a populated safe zone.
    pub outside: u32,
    /// Shots per second.
    pub rate: f32,
    pub min_range: f32,
    pub range: f32,
    /// Seconds a fire, gas or cure cloud stays.
    pub lasts: f32,
}

#[allow(clippy::too_many_arguments)]
const fn w(cost: u32, damage: f32, radius: f32, magazine: u32, reload: f32, outside: u32, rate: f32, min_range: f32, range: f32, lasts: f32) -> Weapon {
    Weapon { cost, damage, radius, magazine, reload, outside, rate, min_range, range, lasts }
}

// Card rows: not read until the loadout merge wires the cards to the table.
#[allow(dead_code)]
pub const AIRSTRIKE: usize = 15;
#[allow(dead_code)]
pub const CRUISE: usize = 16;
#[allow(dead_code)]
pub const CLUSTER: usize = 17;
#[allow(dead_code)]
pub const FIRE_BOMB: usize = 18;
#[allow(dead_code)]
pub const GAS_BOMB: usize = 19;
#[allow(dead_code)]
pub const NUKE: usize = 20;
#[allow(dead_code)]
pub const CURE: usize = 21;
pub const FUEL: usize = 22;

pub const WEAPONS: [Weapon; 23] = [
    //  cost  dmg     radius  mag  reload out rate      min    range   lasts
    w(15, 5.0, 0.0, 180, 6.0, 10, 20.0, 0.0, 262.5, 0.0),          // Garrison (cost, range: by roof area)
    w(75, 10.0, 40.0, 4, 20.0, 3, 5.0 / 60.0, 160.0, 600.0, 0.0),  // Mortar
    w(50, 80.0, 0.0, 20, 5.0, 10, 2.5, 50.0, 400.0, 0.0),          // Sniper
    w(90, 4.0, 0.0, 1000, 0.0, 0, 100.0, 0.0, 75.0, 0.0),          // Turret
    w(1, 0.0, 0.0, 1, 0.0, 0, 0.0, 0.0, 0.0, 0.0),                 // Spikes
    w(15, 40.0, 65.0, 1, 3.0, 0, 0.0, 0.0, 3.0, 0.0),              // Mine (range: trigger)
    w(500, 200.0, 160.0, 1, 15.0, 0, 0.0, 0.0, 0.0, 0.0),          // C4 (reload: arming time)
    w(100, 10.0, 0.0, 1, 12.0, 10, 1.0, 0.0, 420.0, 0.0),          // Railgun
    w(400, 50.0, 140.0, 2, 30.0, 3, 4.0 / 60.0, 500.0, 6500.0, 0.0), // Howitzer
    w(200, 10.0, 22.0, 12, 60.0, 2, 4.0, 200.0, 900.0, 0.0),       // MLRS
    w(120, 10.0, 20.0, 4, 20.0, 3, 5.0 / 60.0, 160.0, 600.0, 8.0), // Fire Mortar
    w(90, 0.0, 50.0, 4, 20.0, 3, 5.0 / 60.0, 160.0, 600.0, 6.0),   // Gas Mortar
    w(10, 0.0, 45.0, 1, 3.0, 0, 0.0, 0.0, 3.0, 8.0),               // Chemical Mine
    w(100, 10.0, 40.0, 1, 0.0, 0, 0.0, 0.0, 0.0, 20.0),            // Napalm Drum
    w(1, 10.0, 3.0, 1, 0.0, 0, 0.0, 0.0, 0.0, 12.0),               // Oil Slick
    w(2, 200.0, 140.0, 6, 15.0, 0, 0.0, 0.0, 0.0, 0.0),            // Airstrike
    w(2, 100.0, 56.0, 4, 2.5, 0, 0.0, 0.0, 0.0, 0.0),              // Cruise Missile
    w(2, 40.0, 22.0, 72, 12.0, 0, 0.0, 0.0, 0.0, 0.0),             // Cluster Bomb
    w(1, 10.0, 48.0, 30, 12.0, 0, 0.0, 0.0, 0.0, 40.0),            // Fire Bomb
    w(1, 0.0, 350.0, 1, 10.0, 0, 0.0, 0.0, 0.0, 60.0),             // Gas Bomb
    w(15, 100_000.0, 1980.0, 1, 45.0, 0, 0.0, 0.0, 0.0, 0.0),      // Nuke
    w(5, 0.0, 20.0, 1, 12.0, 0, 0.0, 0.0, 0.0, 10.0),              // The Cure
    w(0, 100.0, 55.0, 1, 0.5, 0, 0.0, 0.0, 0.0, 0.0),              // Fuel building (radius grows with width, max 350)
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Kind as K;

    #[test]
    fn table_matches_weapons_md() {
        let gun = |k: K, radius, magazine, reload, outside| {
            let w = WEAPONS[k as usize];
            assert_eq!((w.radius, w.magazine, w.reload, w.outside), (radius, magazine, reload, outside), "{}", k.name());
        };
        gun(K::Garrison, 0.0, 180, 6.0, 10);
        gun(K::Sniper, 0.0, 20, 5.0, 10);
        gun(K::Turret, 0.0, 1000, 0.0, 0);
        gun(K::Railgun, 0.0, 1, 12.0, 10);
        gun(K::Mortar, 40.0, 4, 20.0, 3);
        gun(K::FireMortar, 20.0, 4, 20.0, 3);
        gun(K::GasMortar, 50.0, 4, 20.0, 3);
        gun(K::Mlrs, 22.0, 12, 60.0, 2);
        gun(K::Howitzer, 140.0, 2, 30.0, 3);
        for (row, radius, delay, count, lasts) in [
            (NUKE, 1980.0, 45.0, 1, 0.0),
            (GAS_BOMB, 350.0, 10.0, 1, 60.0),
            (K::C4 as usize, 160.0, 15.0, 1, 0.0),
            (AIRSTRIKE, 140.0, 15.0, 6, 0.0),
            (K::Mine as usize, 65.0, 3.0, 1, 0.0),
            (CRUISE, 56.0, 2.5, 4, 0.0),
            (FIRE_BOMB, 48.0, 12.0, 30, 40.0),
            (K::ChemMine as usize, 45.0, 3.0, 1, 8.0),
            (K::Napalm as usize, 40.0, 0.0, 1, 20.0),
            (CLUSTER, 22.0, 12.0, 72, 0.0),
            (CURE, 20.0, 12.0, 1, 10.0),
            (FUEL, 55.0, 0.5, 1, 0.0),
        ] {
            let w = WEAPONS[row];
            assert_eq!((w.radius, w.reload, w.magazine, w.lasts), (radius, delay, count, lasts), "row {row}");
        }
        // docs/ROOFTOP_WEAPONS.md: price, damage, shots per second, blind spot, reach.
        for (k, cost, damage, rate, min, max) in [
            (K::Garrison, 15, 5.0, 20.0, 0.0, 262.5),
            (K::Sniper, 50, 80.0, 2.5, 50.0, 400.0),
            (K::Mortar, 75, 10.0, 5.0 / 60.0, 160.0, 600.0),
            (K::Turret, 90, 4.0, 100.0, 0.0, 75.0),
            (K::GasMortar, 90, 0.0, 5.0 / 60.0, 160.0, 600.0),
            (K::Railgun, 100, 10.0, 1.0, 0.0, 420.0),
            (K::FireMortar, 120, 10.0, 5.0 / 60.0, 160.0, 600.0),
            (K::Mlrs, 200, 10.0, 4.0, 200.0, 900.0),
            (K::Howitzer, 400, 50.0, 4.0 / 60.0, 500.0, 6500.0),
        ] {
            let w = WEAPONS[k as usize];
            assert_eq!((w.cost, w.damage, w.rate, w.min_range, w.range), (cost, damage, rate, min, max), "{}", k.name());
        }
        assert_eq!(WEAPONS[K::Oil as usize].lasts, 12.0);
        assert_eq!((WEAPONS[K::Mine as usize].damage, WEAPONS[K::C4 as usize].damage, WEAPONS[CRUISE].damage), (40.0, 200.0, 100.0));
    }
}
