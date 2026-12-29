//! Bugs found in the code on 2026-12-25: each test failed before its fix.
use super::tests::test_map;
use super::*;

fn civ(x: f32, y: f32) -> Civ {
    Civ { pos: p(x, y), off: p(0.0, 0.0), dir: p(0.0, 0.0), panic: 0.0, goal: 0 }
}

/// No hordes, enough cash, and only these people.
fn quiet(map: Map, civs: Vec<Civ>) -> Game {
    let mut g = Game::new(map, 0, 1);
    g.outbreaks.clear();
    g.tune.die_out_count = 0;
    (g.cash, g.sp) = (100_000, 50);
    (g.initial_civs, g.civs) = (civs.len(), civs);
    g
}

/// A zombie that stays where it is.
fn still(g: &mut Game, at: P) {
    g.spawn_zombie(at);
    g.zombies.last_mut().unwrap().stun = 1e9;
}

fn run(g: &mut Game, seconds: f32) {
    for _ in 0..(seconds / DT).round() as usize {
        (g.stalled, g.phase) = (0.0, Phase::Battle);
        g.step();
    }
}

/// cargo test big_battle -- --ignored --nocapture
#[test]
#[ignore = "prints how long the steps of a big battle take"]
fn big_battle() {
    for stage in [1, 3, 6] {
        let (map, _) = crate::load_map("paris").unwrap();
        let base = civ_base(&map);
        let mut g = Game::new_stage(map, base, crate::SEED, stage);
        g.randomize_outbreaks(11);
        g.cash = 10_000_000;
        let mid = p(g.map.w * 0.5, g.map.h * 0.5);
        let q = |x: f32, y: f32| p(mid.x + x, mid.y + y);
        let _ = g.add_wall(vec![q(-200.0, -200.0), q(200.0, -200.0), q(200.0, 200.0), q(-200.0, 200.0)], true);
        let mut roofs: Vec<P> = g.map.buildings.iter().filter(|b| b.area > 150.0).map(|b| b.center).filter(|&q| g.playable(g.cell(q))).collect();
        roofs.sort_by(|a, b| a.dist(mid).total_cmp(&b.dist(mid)));
        let kinds = [Kind::Garrison, Kind::Mortar, Kind::Sniper, Kind::Garrison, Kind::FireMortar, Kind::Mlrs, Kind::Garrison, Kind::Howitzer, Kind::GasMortar, Kind::Railgun];
        for (i, &at) in roofs.iter().step_by(3).take(300).enumerate() {
            if g.units.len() < 200 {
                let _ = g.place(kinds[i % kinds.len()], at);
            }
        }
        g.start();
        let mut steps: Vec<(f32, f32)> = Vec::new();
        while g.phase == Phase::Battle && g.time < 30.0 {
            let t = std::time::Instant::now();
            g.step();
            g.fx.clear();
            steps.push((t.elapsed().as_secs_f32() * 1000.0, g.time));
        }
        let all = steps.iter().map(|s| s.0).sum::<f32>() / steps.len() as f32;
        steps.sort_by(|a, b| b.0.total_cmp(&a.0));
        println!("stage {stage}, {} guns: {all:.0} ms a step, the slowest {}", g.units.len(), steps.iter().take(5).map(|s| format!("{:.0} ms at {:.2} s", s.0, s.1)).collect::<Vec<_>>().join(", "));
    }
}

#[test]
fn a_gate_in_a_standalone_wall_lets_people_through() {
    let mut g = quiet(test_map(), (0..20).map(|i| civ(80.0 + i as f32 * 0.5, 445.0 + i as f32 * 0.5)).collect());
    g.add_wall(vec![p(120.0, 340.0), p(120.0, 560.0)], false).unwrap();
    g.add_gate(p(120.0, 450.0)).unwrap();
    g.add_goal(Order::Corridor, p(60.0, 450.0), p(200.0, 450.0)).unwrap();
    g.start();
    still(&mut g, p(20.0, 20.0));
    run(&mut g, 60.0);
    assert_eq!(g.civs.iter().filter(|c| c.pos.x > 125.0).count(), 20);
}

#[test]
fn shots_do_not_pile_up_in_a_jammed_gun() {
    let mut g = quiet(test_map(), vec![civ(110.0, 80.0)]);
    g.add_wall(vec![p(80.0, 60.0), p(160.0, 60.0), p(160.0, 160.0), p(80.0, 160.0)], true).unwrap();
    g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
    g.horde = Some(horde::Horde::new(Vec::new(), Vec::new()));
    g.start();
    still(&mut g, p(115.0, 180.0));
    g.horde.as_mut().unwrap().brains = 200;
    g.horde_power(horde::Power::Jam, p(115.0, 115.0)).unwrap();
    let (mut last, mut most) = (g.units[0].ammo, 0);
    for _ in 0..(14.0 / DT) as usize {
        g.zombies[0].damage = -1e9;
        run(&mut g, DT);
        most = most.max(last.saturating_sub(g.units[0].ammo));
        last = g.units[0].ammo;
    }
    assert!(most <= 2, "{most} rounds in one step");
}

/// 4 HP is 5.2 with the perk; the first garrison hit takes 5.
#[test]
fn thick_hide_zombies_can_be_killed() {
    let mut g = quiet(test_map(), vec![civ(110.0, 80.0)]);
    g.place(Kind::Garrison, p(115.0, 115.0)).unwrap();
    g.horde = Some(horde::Horde::new(vec![horde::ZPerk::ThickHide], Vec::new()));
    (g.tune.zombie_hp_delay, g.tune.zombie_hp_per_minute, g.tune.zombie_hp_max) = (0.0, 1e6, 4.0);
    g.start();
    g.units[0].cooldown = 0.0;
    still(&mut g, p(115.0, 175.0));
    run(&mut g, 10.0);
    assert!(g.zombies.is_empty());
}

#[test]
fn a_driver_gets_off_a_fallen_bridge_and_out_of_the_rubble() {
    let tower = "zmap 1\nname T\nsize 600 600\nW 0 0 20 0 20 600 0 600\nB 150 280 280 320 280 320 320 280 320\n";
    for (map, at) in [(test_map(), p(300.0, 300.0)), (Map::parse(tower).unwrap(), p(380.0, 300.0))] {
        let mut g = quiet(map, vec![civ(100.0, 100.0)]);
        g.buy(Card::Vehicle(VKind::Tank)).unwrap();
        g.start();
        g.time = 30.0;
        still(&mut g, p(550.0, 20.0));
        g.use_card(Card::Vehicle(VKind::Tank), at, at).unwrap();
        if g.bridges.is_empty() {
            g.demolish(p(300.0, 300.0), p(400.0, 300.0)).unwrap();
        } else {
            g.vehicles[0].pos = at;
            g.collapse(0);
            g.walls_changed();
        }
        g.order_vehicle(0, p(400.0, 500.0));
        run(&mut g, 40.0);
        assert!(g.vehicles[0].pos.dist(p(400.0, 500.0)) < 30.0, "stuck at {:.0} {:.0}", g.vehicles[0].pos.x, g.vehicles[0].pos.y);
    }
}

/// The zone's west wall runs over the bridge.
#[test]
fn a_bridge_that_falls_breaks_the_wall_on_it() {
    let mut g = quiet(test_map(), vec![civ(400.0, 300.0)]);
    g.add_wall(vec![p(300.0, 200.0), p(460.0, 200.0), p(460.0, 400.0), p(300.0, 400.0)], true).unwrap();
    g.start();
    g.collapse(0);
    assert!(g.zones[0].breached);
}

#[test]
fn a_bus_unloads_in_a_zone_shaped_like_a_c() {
    let mut g = quiet(test_map(), (0..100).map(|i| civ(200.0 + (i % 10) as f32, 440.0 + (i / 10) as f32)).collect());
    g.add_wall(vec![p(60.0, 340.0), p(260.0, 340.0), p(260.0, 370.0), p(90.0, 370.0), p(90.0, 540.0), p(260.0, 540.0), p(260.0, 570.0), p(60.0, 570.0)], true).unwrap();
    g.buy(Card::Vehicle(VKind::Bus)).unwrap();
    g.start();
    g.time = 20.0;
    still(&mut g, p(20.0, 20.0));
    g.use_card(Card::Vehicle(VKind::Bus), p(205.0, 445.0), p(205.0, 445.0)).unwrap();
    run(&mut g, 60.0);
    assert!(g.civs.iter().filter(|c| g.inside[g.cell(c.pos)] > 0).count() > 50);
}

#[test]
fn refund_all_gives_gate_upgrades_back() {
    for mode in Mode::ALL {
        let mut g = Game::ruled(test_map(), 200, 1, 1, Rules { mode, ..Default::default() });
        g.cash += 5000;
        g.base_cash += 5000;
        let cash = g.cash;
        g.add_wall(vec![p(60.0, 60.0), p(180.0, 60.0), p(180.0, 180.0), p(60.0, 180.0)], true).unwrap();
        g.add_gate(p(120.0, 180.0)).unwrap();
        g.upgrade_gate(0).unwrap();
        g.upgrade_gate(0).unwrap();
        g.refund_all();
        assert_eq!(g.cash, cash, "{}", mode.name());
    }
}

/// The second howitzer costs 200 more: the one that is left must cost the first one's price, whichever goes.
#[test]
fn howitzers_can_be_refunded_in_any_order() {
    let roofs = [p(115.0, 115.0), p(215.0, 115.0)];
    let left = |sold: usize| {
        let mut g = quiet(Map::parse("zmap 1\nname T\nsize 600 600\nB 12 100 100 130 100 130 130 100 130\nB 12 200 100 230 100 230 130 200 130\n").unwrap(), Vec::new());
        roofs.iter().for_each(|&q| g.place(Kind::Howitzer, q).unwrap());
        g.refund(roofs[sold]).unwrap();
        100_000 - g.cash
    };
    assert_eq!(left(0), left(1));
}

/// Eight zombies behind a mound, the ninth in the open beside it, further off.
#[test]
fn zombies_behind_a_hill_do_not_hide_the_one_in_the_open() {
    let mut map = Map::parse("zmap 1\nname T\nsize 600 600\nB 12 280 280 310 280 310 310 280 310\n").unwrap();
    let mut h = vec![0.0; 60 * 60];
    (h[29 * 60 + 20], h[29 * 60 + 21]) = (60.0, 60.0);
    map.elev = crate::map::Elev { cols: 60, rows: 60, h, credit: String::new() };
    let mut g = quiet(map, vec![civ(590.0, 590.0)]);
    g.place(Kind::Sniper, p(295.0, 295.0)).unwrap();
    g.start();
    (g.units[0].cooldown, g.units[0].aim) = (0.0, std::f32::consts::PI);
    for i in 0..8 {
        still(&mut g, p(175.0, 292.0 + i as f32 * 0.8));
    }
    still(&mut g, p(150.0, 330.0));
    run(&mut g, 5.0);
    assert_eq!(g.kills, 1);
}

/// cargo test overlooked -- --ignored --nocapture
#[test]
#[ignore = "prints how often people overlook a zombie in the open"]
fn overlooked() {
    let mut g = {
        let (map, _) = crate::load_map("paris").unwrap();
        crate::fresh_game(map, 1, 11)
    };
    g.start();
    let (mut open, mut missed) = (0, 0);
    for s in 0..1200 {
        g.step();
        g.fx.clear();
        if s % 20 != 0 || g.phase != Phase::Battle {
            continue;
        }
        g.index_zombies();
        for c in &g.civs {
            let mut any = false;
            g.zombies_near(c.pos, g.tune.civ_panic_radius, |i, _| {
                any |= g.clear(c.pos, g.zombies[i].pos);
                !any
            });
            open += any as u32;
            missed += (any && g.scare(c.pos).is_none()) as u32;
        }
    }
    println!("{open} looks with a zombie in the open, {missed} saw nothing: {:.1}%", 100.0 * missed as f32 / open.max(1) as f32);
}

#[test]
fn a_fuel_building_brought_down_on_purpose_goes_up() {
    let map = Map::parse("zmap 1\nname T\nsize 600 600\nB 150 280 280 320 280 320 320 280 320\nS explosive 0\n").unwrap();
    let mut g = quiet(map, vec![civ(20.0, 580.0)]);
    g.start();
    g.time = 30.0;
    still(&mut g, p(300.0, 260.0));
    g.demolish(p(300.0, 300.0), p(400.0, 300.0)).unwrap();
    run(&mut g, 2.0);
    assert!(g.specials[0].destroyed && g.zombies.is_empty());
}

#[test]
fn a_direct_gun_shoots_an_exploding_zombie_before_a_nearer_plain_one() {
    let mut g = quiet(test_map(), vec![]);
    let u = Unit { kind: Kind::Turret, pos: p(100.0, 100.0), building: None, level: 0, base: 0, paid: 0, aim: 0.0, ammo: 1, reloads: 0, cooldown: 0.0, fuse: None, dead: false, kills: 0 };
    still(&mut g, p(130.0, 100.0));
    still(&mut g, p(160.0, 100.0));
    g.zombies[1].kind = Mutant::Explosive;
    g.index_zombies();
    assert_eq!(g.find_target(&u, 0.0, 400.0, None, true), Some(1));
}

#[test]
fn explosions_on_one_spot_hurt_a_wall_once_in_ten_seconds() {
    let mut g = quiet(test_map(), vec![]);
    g.add_wall(vec![p(60.0, 60.0), p(140.0, 60.0), p(140.0, 140.0), p(60.0, 140.0)], true).unwrap();
    g.start();
    let c = g.cell(p(100.0, 60.0));
    let full = g.wall_hp[c];
    let burst = |g: &mut Game, n: usize| {
        for _ in 0..n {
            g.spawn_zombie(p(100.0, 57.0));
            g.zombies.last_mut().unwrap().kind = Mutant::Explosive;
        }
        g.run_explosive();
    };
    burst(&mut g, 10);
    assert!((g.wall_hp[c] - 0.9 * full).abs() < 1.0, "{} of {full}", g.wall_hp[c]);
    g.time += 11.0;
    burst(&mut g, 1);
    assert!((g.wall_hp[c] - 0.8 * full).abs() < 1.0, "{} of {full}", g.wall_hp[c]);
}

#[test]
fn militia_are_drawn_from_the_whole_circle() {
    // In place order, as a big city's list is: top of the circle first.
    let civs = (0..200).map(|i| civ(100.0, 50.0 + i as f32 * 0.5)).collect();
    let mut g = quiet(test_map(), civs);
    assert_eq!(g.arm_civilians(p(100.0, 100.0), 150.0, 0.1), 20);
    assert_eq!((g.civs.len(), g.officers.len()), (180, 20));
    let top = g.officers.iter().filter(|o| o.pos.y < 100.0).count();
    assert!((3..=17).contains(&top), "{top} of 20 from the top half");
}

#[test]
fn mortars_do_not_fire_as_one() {
    let mut g = quiet(test_map(), vec![]);
    g.place(Kind::Mortar, p(115.0, 115.0)).unwrap();
    g.place(Kind::Mortar, p(115.0, 115.0)).ok();
    let u = g.units[0].clone();
    g.units = vec![u.clone(), u];
    g.start();
    assert_ne!(g.units[0].cooldown, g.units[1].cooldown);
}

#[test]
fn a_citys_special_buildings_are_the_same_at_every_stage() {
    let city = std::sync::Arc::new(crate::map::Map::parse(include_str!("../../maps/kotka.map")).unwrap());
    for landmarks in [false, true] {
        let at = |stage| {
            let rules = Rules { mutators: if landmarks { 1 << Mutator::Landmark as u8 } else { 0 }, ..Default::default() };
            let g = Game::build(city.clone(), 500, stage as u64, stage, Tuning::default(), rules);
            g.specials.iter().map(|s| (g.map.building_id(s.building), s.ability)).collect::<Vec<_>>()
        };
        let (a, b) = (at(1), at(2));
        assert!(!a.is_empty() && a.iter().all(|s| b.contains(s)), "{a:?} not kept in {b:?}");
    }
}

#[test]
fn a_step_done_in_parts_ends_like_a_whole_one() {
    let run = |parts: bool| {
        let mut g = quiet(test_map(), (0..200).map(|i| civ(80.0 + (i % 20) as f32 * 3.0, 80.0 + (i / 20) as f32 * 3.0)).collect());
        g.start();
        g.spawn_zombie(p(90.0, 90.0));
        for _ in 0..200 {
            if parts {
                assert!(!g.step_part() && g.mid_step());
            }
            g.step();
            assert!(!g.mid_step());
        }
        (g.time, g.civs.len(), g.zombies.iter().map(|z| (z.pos.x, z.pos.y)).collect::<Vec<_>>())
    };
    assert_eq!(run(false), run(true));
}

#[test]
fn the_long_steps_of_a_huge_horde_do_not_jump_a_wall() {
    let mut g = quiet(test_map(), vec![civ(115.0, 115.0)]);
    g.add_wall(vec![p(80.0, 80.0), p(150.0, 80.0), p(150.0, 150.0), p(80.0, 150.0)], true).unwrap();
    g.start();
    g.spawn_zombie(p(115.0, 170.0));
    g.step();
    let zombie = g.zombies[0];
    // Every stride from 4 to 12 m, from every distance just short of the wall.
    for speed in (80..=240).step_by(5) {
        for k in 0..200 {
            let mut z = Zombie { pos: p(115.0, 153.5 + k as f32 * 0.1), dir: p(0.0, -1.0), lock: 0.0, ..zombie };
            g.lurch(&mut z, k, &g.prey, speed as f32);
            assert_eq!(g.inside[g.cell(z.pos)], 0, "from {} at {speed} m/s", 153.5 + k as f32 * 0.1);
        }
    }
}

#[test]
fn refund_takes_a_zone_only_by_its_wall_and_a_fallen_wall_is_named() {
    let mut g = quiet(test_map(), vec![civ(115.0, 115.0)]);
    g.add_wall(vec![p(40.0, 40.0), p(200.0, 40.0), p(200.0, 200.0), p(40.0, 200.0)], true).unwrap();
    assert!(g.refund(p(60.0, 60.0)).is_err() && g.zones.len() == 1);
    g.start();
    g.breach(g.cell(p(40.0, 120.0)));
    assert_eq!(g.fell.map(|f| (f.1, f.2)), Some(("West", false)));
    g.phase = Phase::Planning;
    g.refund(p(40.0, 120.0)).unwrap();
    assert!(g.zones.is_empty());
}
