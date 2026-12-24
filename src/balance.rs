//! Bot matches to tune the two-player numbers: `cargo test --release balance -- --ignored --nocapture`.

use super::horde::{Horde, Power, ZPerk, ROUND_SECONDS};
use super::*;
use crate::map::{p, P};

/// Walls the biggest crowd the coverage limit allows, opens two gates and spends the rest on guns.
fn defend(g: &mut Game) {
    let crowd = |g: &Game, q: P, h: f32| g.civs.iter().filter(|c| (c.pos.x - q.x).abs() < h && (c.pos.y - q.y).abs() < h).count();
    let spots: Vec<P> = g.civs.iter().step_by(60).map(|c| c.pos).collect();
    for half in [110.0, 90.0, 70.0, 50.0] {
        if g.zone_count() > 0 {
            break;
        }
        let mut best: Vec<P> = spots.clone();
        best.sort_by_key(|&q| std::cmp::Reverse(crowd(g, q, half)));
        for q in best.into_iter().take(10) {
            let square = vec![p(q.x - half, q.y - half), p(q.x + half, q.y - half), p(q.x + half, q.y + half), p(q.x - half, q.y + half)];
            if g.quote_wall(&square, true).0 < g.cash * 2 / 3 && g.add_wall(square, true).is_ok() {
                for k in 0..32 {
                    let t = k as f32 / 4.0;
                    let side = (k / 8) as usize;
                    let f = (t % 2.0 - 1.0) * half * 0.8;
                    let at = [p(q.x + f, q.y - half), p(q.x + half, q.y + f), p(q.x + f, q.y + half), p(q.x - half, q.y + f)][side];
                    if g.gates.len() < 2 && g.cash > 0 {
                        let _ = g.add_gate(at);
                    }
                }
                break;
            }
        }
    }
    let Some(zone) = g.zones.first().map(|z| z.poly.clone()) else { return };
    let mid = p((zone[0].x + zone[2].x) * 0.5, (zone[0].y + zone[2].y) * 0.5);
    let mut near: Vec<P> = g.map.buildings.iter().map(|b| b.poly[0]).filter(|q| q.dist(mid) < 120.0).collect();
    near.sort_by(|a, b| a.dist(mid).total_cmp(&b.dist(mid)));
    for (i, q) in near.into_iter().enumerate() {
        let kind = [Kind::Garrison, Kind::Turret, Kind::Garrison, Kind::Mortar, Kind::Sniper][i % 5];
        let inside = |v: &P| crate::map::point_in(&zone, *v);
        if inside(&q) {
            let _ = g.place(kind, q);
        } else if i % 3 == 0 {
            let _ = g.place(Kind::Garrison, q);
        }
    }
}

/// Spends brains as they come: rallies the back of the horde at the nearest crowd, mutates, casts.
fn attack(g: &mut Game, turn: u64) {
    if g.zombies.is_empty() || g.civs.is_empty() {
        return;
    }
    let z = g.zombies[(turn as usize * 37) % g.zombies.len()].pos;
    let near = g.civs.iter().map(|c| c.pos).min_by(|a, b| a.dist(z).total_cmp(&b.dist(z))).unwrap();
    let _ = g.horde_rally(z, near);
    let gate = g.gates.first().copied().unwrap_or(near);
    let front = g.zombies.iter().map(|z| z.pos).min_by(|a, b| a.dist(gate).total_cmp(&b.dist(gate))).unwrap();
    let _ = g.horde_mutate((turn % 6) as usize, front);
    if front.dist(gate) < 80.0 {
        for power in [Power::Jam, Power::Lure, Power::Confuse, Power::Frenzy] {
            let _ = g.horde_power(power, gate);
        }
    }
}

fn play(map: &str, seed: u64, defended: bool, zombies: bool) -> (f32, f32, bool) {
    let (map, _) = crate::load_map(map).unwrap();
    let mut g = crate::fresh_game(map, 1, seed);
    super::horde::versus_tune(&mut g.tune);
    let env = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    g.tune.zombie_speed_min = env("ZMIN", g.tune.zombie_speed_min);
    g.tune.zombie_speed_max = env("ZMAX", g.tune.zombie_speed_max);
    g.tune.outbreak_size = env("SIZE", g.tune.outbreak_size as f32) as u32;
    if defended {
        defend(&mut g);
    }
    if zombies {
        g.horde = Some(Horde::new(vec![ZPerk::Contagion, ZPerk::Gnaw], Vec::new()));
    }
    g.start();
    if let (Some(h), Ok(v)) = (&mut g.horde, std::env::var("INC")) {
        h.incubation = v.parse().unwrap();
    }
    let mut at = [0.0f32; 3];
    while g.phase == Phase::Battle && g.time < ROUND_SECONDS {
        if zombies && g.tick % 100 == 0 {
            let turn = g.tick / 100 + seed;
            attack(&mut g, turn);
        }
        g.step();
        for (t, mark) in at.iter_mut().zip([75.0, 50.0, 25.0]) {
            if *t == 0.0 && g.saved_percent() < mark {
                *t = g.time;
            }
        }
    }
    println!("  seed {seed} {}{}: saved {:.0}% at {:.0}s, <75% {:.0}s <50% {:.0}s <25% {:.0}s, zombies {}", if defended { "walls+guns" } else { "no defence" }, if zombies { " vs player" } else { "" }, g.saved_percent(), g.time, at[0], at[1], at[2], g.zombies.len());
    (g.saved_percent(), g.time, g.phase == Phase::Won || g.phase == Phase::Battle)
}

#[test]
#[ignore]
fn balance() {
    for map in ["paris", "helsinki", "kotka"] {
        println!("{map}");
        for seed in [1, 2, 3, 4] {
            for (d, z) in [(false, false), (true, false), (true, true)] {
                play(map, seed, d, z);
            }
        }
    }
}
