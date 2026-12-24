//! Every number the player can change from the in-game control panel lives here.
//! The simulation reads them as `self.tune.<field>`.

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
    pub mutant_hp_multiplier: f32,
    pub shield_block: f32,
    /// Seconds between mosh pits, 0 turns them off; first stage that has them.
    pub mosh_interval: f32,
    pub mosh_from_stage: u32,
    /// A gate or wall at or below this share of its health is flagged with a red circle.
    pub wall_warning: f32,
    // Economy
    pub cash_multiplier: f32,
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
            bite_wall_dps: 12.0,
            outbreak_size: 25,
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
            mutant_hp_multiplier: 3.0,
            shield_block: 3.0,
            mosh_interval: 15.0,
            mosh_from_stage: 2,
            wall_warning: 0.25,
            cash_multiplier: 1.0,
            skill_points: 2,
            vehicles: [
                //cost speed damage rate  min  range  ammo rearm blast
                v(2, 60.0, 10.0, 50.0, 0.0, 150.0, 1000, 30.0, 0.0),
                v(3, 45.0, 10.0, 8.0, 0.0, 160.0, 400, 10.0, 0.0),
                v(2, 15.0, 60.0, 0.5, 30.0, 220.0, 12, 15.0, 30.0),
                v(3, 80.0, 60.0, 1.0 / 6.0, 0.0, 450.0, 12, 30.0, 35.0),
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
