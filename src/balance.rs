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

/// The card the bot buys with all its skill points (CARD=index in `Card::ALL`, default fire bombs).
fn card() -> Card {
    Card::ALL[std::env::var("CARD").ok().and_then(|v| v.parse().ok()).unwrap_or(11)]
}

/// Drops a card on the thickest knot of zombies, like a defender watching the map.
fn strike(g: &mut Game) {
    let c = card();
    if g.uses_left(c) == 0 {
        return;
    }
    let near = |q: P| g.zombies.iter().filter(|z| z.pos.dist(q) < 60.0).count();
    let Some(at) = g.zombies.iter().step_by(1 + g.zombies.len() / 200).map(|z| z.pos).max_by_key(|&q| near(q)) else { return };
    let _ = g.use_card(c, p(at.x - 80.0, at.y), p(at.x + 80.0, at.y));
}

/// Spends brains as they come: rallies the back of the horde at the nearest crowd, mutates, casts.
fn attack(g: &mut Game, turn: u64) {
    if g.zombies.is_empty() || g.civs.is_empty() {
        return;
    }
    let z = g.zombies[(turn as usize * 37) % g.zombies.len()].pos;
    let near = g.civs.iter().map(|c| c.pos).min_by(|a, b| a.dist(z).total_cmp(&b.dist(z))).unwrap();
    let _ = g.horde_rally(z, near);
    let gate = g.gates.first().map_or(near, |g| g.at);
    let front = g.zombies.iter().map(|z| z.pos).min_by(|a, b| a.dist(gate).total_cmp(&b.dist(gate))).unwrap();
    let _ = g.horde_mutate((turn % 6) as usize, front);
    if front.dist(gate) < 80.0 {
        for power in [Power::Jam, Power::Lure, Power::Confuse, Power::Frenzy] {
            let _ = g.horde_power(power, gate);
        }
    }
}

fn play(map: &str, seed: u64, defended: bool, zombies: bool) -> (f32, f32, bool) {
    let name = map;
    let (map, _) = crate::load_map(map).unwrap();
    let mut g = crate::fresh_game(map, std::env::var("STAGE").ok().and_then(|v| v.parse().ok()).unwrap_or(1), seed);
    super::horde::versus_tune(&mut g.tune);
    super::horde::versus_hordes(&mut g, seed);
    let env = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    g.tune.zombie_speed_min = env("ZMIN", g.tune.zombie_speed_min);
    g.tune.zombie_speed_max = env("ZMAX", g.tune.zombie_speed_max);
    g.tune.outbreak_size = env("SIZE", g.tune.outbreak_size as f32) as u32;
    g.tune.turn_delay = env("INC", g.tune.turn_delay);
    if defended {
        defend(&mut g);
        while g.buy(card()).is_ok() {}
    }
    if zombies {
        g.horde = Some(Horde::new(vec![ZPerk::Contagion, ZPerk::Gnaw], Vec::new()));
    }
    g.start();
    let mut at = [0.0f32; 3];
    while g.phase == Phase::Battle && g.time < ROUND_SECONDS {
        if zombies && g.tick % 100 == 0 {
            let turn = g.tick / 100 + seed;
            attack(&mut g, turn);
        }
        // First look after two seconds, then one card every ten.
        if defended && g.tick % 200 == 40 {
            strike(&mut g);
        }
        g.step();
        for (t, mark) in at.iter_mut().zip([75.0, 50.0, 25.0]) {
            if *t == 0.0 && g.saved_percent() < mark {
                *t = g.time;
            }
        }
    }
    println!("  {name} seed {seed} {}{}: saved {:.0}% at {:.0}s, <75% {:.0}s <50% {:.0}s <25% {:.0}s, zombies {}", if defended { "walls+guns" } else { "no defence" }, if zombies { " vs player" } else { "" }, g.saved_percent(), g.time, at[0], at[1], at[2], g.zombies.len());
    (g.saved_percent(), g.time, g.phase == Phase::Won || g.phase == Phase::Battle)
}

#[test]
#[ignore]
fn balance() {
    let seeds: u64 = std::env::var("SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
    let maps = std::env::var("MAPS").unwrap_or("paris helsinki kotka paris-north".into());
    for map in maps.split(' ') {
        let results: Vec<_> = std::thread::scope(|s| {
            let runs: Vec<_> = (1..=seeds).map(|seed| s.spawn(move || play(map, seed, true, true))).collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        println!("WINS {map}: defender {} of {seeds}", results.iter().filter(|r| r.2).count());
    }
}
