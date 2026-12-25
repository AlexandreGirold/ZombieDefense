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
    let horde = g.tune.outbreak_size as usize;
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
    g.hazards.push(Hazard { by: By::Nobody, wild: false, at, radius: 10.0, left: 5.0, effect: Effect::Fire(1.0, 5.0) });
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

#[test]
fn a_panicked_person_runs_for_a_gate_only_from_close_by() {
    // A gate at x = 420; the zombie is beside the way, so running for the gate is not running at it.
    for (from, makes_for_it) in [(340.0, true), (120.0, false)] {
        let mut g = quiet();
        g.add_wall(vec![p(420.0, 270.0), p(480.0, 270.0), p(480.0, 330.0), p(420.0, 330.0)], true).unwrap();
        g.add_gate(p(420.0, 300.0)).unwrap();
        g.civs = vec![civ(from, 300.0)];
        g.start();
        g.spawn_zombie(p(from, 330.0));
        g.zombies[0].stun = 1e9;
        run(&mut g, 2.0);
        let q = g.civs[0].pos;
        // Fleeing the zombie goes north; running for the gate goes east.
        assert_eq!(q.x - from > (300.0 - q.y).abs(), makes_for_it, "from {from}: {} {}", q.x, q.y);
    }
}
