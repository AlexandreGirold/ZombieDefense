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
    let g = Game::new(Map::parse(include_str!("../../maps/paris.map")).unwrap(), 0, 7);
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
    for _ in 0..(230.0 / DT) as usize {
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
    g.blasts.push(Blast { at: p(140.0, 115.0), radius: 20.0, damage: 1.0, delay: 0.0, hits_safe_zones: false, heavy: true, structure: 100.0, effect: Effect::Damage, by: By::Nobody, unit: None, from: None });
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
