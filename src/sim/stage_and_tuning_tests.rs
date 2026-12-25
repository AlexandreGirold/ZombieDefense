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
    // Later stages add to each horde.
    g.stage = 2;
    g.start();
    assert_eq!(g.zombies.len(), (4 + tuning::HORDE_PER_STAGE as usize) * g.outbreaks.len());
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
    for text in [include_str!("../../maps/paris.map"), include_str!("../../maps/helsinki.map")] {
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

#[test]
fn what_is_built_stays_in_place_when_a_city_window_moves() {
    let text = "zmap 1\nsize 6000 3000\nB 9 2000 1400 2030 1400 2030 1430 2000 1430\nA 1800 1200 2400 1200 2400 1700 1800 1700\nA 100 100 5900 100 5900 2900 100 2900\nZ\n";
    let mut g = Game::new(Map::parse(text).unwrap(), 100, 1);
    let at = |g: &Game, q: P| p(q.x + g.map.origin.x, q.y + g.map.origin.y);
    g.cash = 100_000;
    let o = g.map.origin;
    g.add_wall([(1950.0, 1350.0), (2100.0, 1350.0), (2100.0, 1500.0), (1950.0, 1500.0)].map(|(x, y)| p(x - o.x, y - o.y)).to_vec(), true).unwrap();
    g.place(Kind::Garrison, p(2015.0 - o.x, 1415.0 - o.y)).unwrap();
    let (corner, unit) = (at(&g, g.zones[0].poly[0]), at(&g, g.units[0].pos));
    let n = g.next_stage().unwrap();
    assert!(n.stage == 2 && n.next_stage().is_none() && n.map.origin != o);
    assert_eq!((at(&n, n.zones[0].poly[0]), at(&n, n.units[0].pos), n.units[0].building), (corner, unit, Some(0)));
}
