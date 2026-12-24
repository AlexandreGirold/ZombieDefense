//! One check per spec gap: sniper priority, bridge damage, Supply, corridor width, giants, drag-paint.

use super::tests::test_map;
use super::*;

fn still() -> Game {
    let mut g = Game::new(test_map(), 0, 3);
    g.outbreaks.clear();
    (g.tune.zombie_speed_min, g.tune.zombie_speed_max, g.tune.die_out_count) = (0.0, 0.0, 0);
    g.civs = vec![Civ { pos: p(500.0, 500.0), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }];
    g.initial_civs = 1;
    g
}

#[test]
fn snipers_shoot_mutants_before_nearer_zombies() {
    let mut g = still();
    g.place(Kind::Sniper, p(115.0, 115.0)).unwrap();
    g.aim(0, std::f32::consts::FRAC_PI_2);
    g.start();
    g.spawn_zombie(p(115.0, 200.0));
    g.spawn_zombie(p(115.0, 400.0));
    g.zombies[1].kind = Mutant::Shielded;
    g.index_zombies();
    let u = g.units[0].clone();
    let t = g.find_target(&u, 50.0, 400.0, u.kind.cone(), false).unwrap();
    assert_eq!(g.zombies[t].kind, Mutant::Shielded);
}

#[test]
fn cluster_bombs_and_ship_shells_damage_bridges_only() {
    let mut g = still();
    g.sp = 100;
    g.buy(Card::Cluster).unwrap();
    g.start();
    let full = g.bridges[0].hp;
    g.use_card(Card::Cluster, p(300.0, 300.0), p(300.0, 300.0)).unwrap();
    assert!(g.blasts.iter().all(|b| !b.heavy && b.structure > 0.0));
    for _ in 0..(20.0 / DT) as usize {
        g.phase = Phase::Battle; // nothing left to fight would end it
        g.step();
    }
    assert!(g.bridges[0].down || g.bridges[0].hp < full);

    let ship = VKind::Battleship;
    // A wide river so the hull floats, with a zombie on the bridge to shoot at.
    let map = Map::parse("zmap 1\nname T\nsize 600 600\nW 200 0 400 0 400 600 200 600\nG 10 190 300 410 300\n").unwrap();
    let mut g = Game::new(map, 0, 3);
    g.outbreaks.clear();
    g.tune.vehicles[ship as usize].min_range = 0.0;
    (g.tune.zombie_speed_min, g.tune.zombie_speed_max, g.tune.outside_delay) = (0.0, 0.0, 0.0);
    g.cash = 100_000;
    g.place_ship(p(300.0, 150.0)).unwrap();
    g.start();
    g.spawn_zombie(p(300.0, 300.0));
    g.zombies[0].damage = -1e9;
    let full = g.bridges[0].hp;
    for _ in 0..(8.0 / DT) as usize {
        g.phase = Phase::Battle;
        g.step();
    }
    assert!(g.bridges[0].hp < full);
}

#[test]
fn supply_speeds_up_the_battleship_reload() {
    let rearm = |supplied: bool| {
        let mut g = Game::new(Map::parse("zmap 1\nname T\nsize 600 600\nW 200 0 400 0 400 600 200 600\n").unwrap(), 0, 3);
        g.outbreaks.clear();
        g.cash = 100_000;
        g.place_ship(p(300.0, 300.0)).unwrap();
        g.start();
        if supplied {
            g.specials.push(Special { building: 0, ability: Ability::Supply, pos: p(300.0, 300.0), radius: 600.0, active: true, destroyed: false, pursue: false, timer: 0.0 });
        }
        g.vehicles[0].ammo = 0;
        g.run_vehicles();
        g.vehicles[0].rearm
    };
    assert!((rearm(false) / rearm(true) - 1.3).abs() < 0.01);
}

#[test]
fn corridor_cost_follows_its_width() {
    let mut g = still();
    g.cash = 1000;
    g.add_order(Order::Corridor, p(20.0, 500.0), p(220.0, 500.0), 300.0).unwrap();
    assert_eq!((g.goals[0].radius, g.cash), (150.0, 1000 - 72));
    g.add_goal(Order::Corridor, p(20.0, 500.0), p(220.0, 500.0)).unwrap();
    assert_eq!((g.goals[1].radius, g.cash), (75.0, 1000 - 72 - 51));
}

#[test]
fn a_mosh_pit_merges_ten_zombies_into_a_giant() {
    let mut g = still();
    (g.tune.mosh_interval, g.tune.giant_share) = (0.0, 1.0);
    g.start();
    for i in 0..25 {
        g.spawn_zombie(p(100.0 + (i % 5) as f32, 300.0 + (i / 5) as f32));
    }
    g.pits.push(Pit { pos: p(102.0, 302.0), left: DT });
    g.index_zombies();
    g.run_pits();
    let giants: Vec<Zombie> = g.zombies.iter().copied().filter(|z| z.kind == Mutant::Giant).collect();
    assert_eq!((giants.len(), g.zombies.len()), (2, 7));
    assert_eq!(g.max_hp(&giants[0]), 9.0 * g.zombie_hp());
}

#[test]
fn drag_paint_places_upgrades_and_refunds() {
    let mut g = still();
    g.cash = 100_000;
    g.paint_place(Kind::C4, p(20.0, 500.0)).unwrap();
    assert!(g.paint_place(Kind::C4, p(60.0, 500.0)).is_err());
    g.paint_place(Kind::C4, p(120.0, 500.0)).unwrap();
    g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
    let mut done = Vec::new();
    for _ in 0..3 {
        g.paint_upgrade(p(115.0, 115.0), &mut done).unwrap();
    }
    assert_eq!(g.units[2].level, 1);
    g.add_wall(vec![p(60.0, 200.0), p(160.0, 200.0)], false).unwrap();
    g.paint_refund(p(100.0, 200.0)).unwrap();
    g.paint_refund(p(20.0, 500.0)).unwrap();
    assert_eq!((g.units.len(), g.zones.len()), (2, 1));
}
