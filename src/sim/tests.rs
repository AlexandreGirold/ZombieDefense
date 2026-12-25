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
    assert_eq!(g.alerts(0..g.wall_hp.len()).len(), 1);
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
    assert!(g.alerts(0..g.wall_hp.len()).is_empty());
    let wall: Vec<usize> = (0..g.wall_hp.len()).filter(|&c| g.wall_hp[c] > 0.0).take(3).collect();
    for &c in &wall {
        g.wall_hp[c] *= 0.2;
    }
    assert_eq!(g.alerts(0..g.wall_hp.len()).len(), 1);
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
    let blast = |x, y| Blast { at: p(x, y), radius: 30.0, damage: 1.0, delay: 0.0, hits_safe_zones: false, heavy: false, structure: 0.0, effect: Effect::Damage, by: By::Nobody, unit: None, from: None };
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
