//! Every number the player can change from the in-game control panel lives here.
//! The simulation reads them as `self.tune.<field>`.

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
    // Economy
    pub cash_multiplier: f32,
    pub skill_points: u32,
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
            cash_multiplier: 1.0,
            skill_points: 2,
        }
    }
}
