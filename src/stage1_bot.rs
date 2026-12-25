//! Single-player balance bot: `cargo test --release stage1 -- --ignored --nocapture`.
//! Env: MAPS="kotka paris", STAGE, SEEDS, STYLES, BASE (people on stage 1), SP, CARDS=air|none.
use super::*;
const SEED_GAME: u64 = crate::SEED;
use crate::map::{p, P};

fn play(map: &str, seed: u64, style: u32, verbose: bool) -> (bool, f32, f32) {
    let (map, _) = crate::load_map(map).unwrap();
    let stage: usize = std::env::var("STAGE").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    if stage > map.stage_count() {
        return (false, 0.0, 0.0);
    }
    let base = std::env::var("BASE").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| civ_base(&map));
    let mut g = Game::opened(map, base, SEED_GAME, stage, Rules::default());
    let env = |k: &str, d: f32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    g.tune.turn_delay = env("DELAY", g.tune.turn_delay);
    g.tune.bite_wall_dps = env("BITE", g.tune.bite_wall_dps);
    g.tune.outbreaks_per_km2 = env("OUT", g.tune.outbreaks_per_km2);
    g.tune.outbreaks_min = env("MIN", g.tune.outbreaks_min as f32) as u32;
    g.tune.outbreak_size = env("SIZE", g.tune.outbreak_size as f32) as u32;
    g.tune.card_waits = env("WAITS", 1.0);
    g.randomize_outbreaks(seed);
    let cash0 = g.cash;
    let spots: Vec<P> = g.civs.iter().step_by(40).map(|c| c.pos).collect();
    let count = |g: &Game, sq: &[P]| g.civs.iter().filter(|c| crate::map::point_in(sq, c.pos)).count();
    // style: 0 big zone, gates up first; 1 compact zone; 2 big zone, turrets round the walls; 3 one gate.
    // 5: a compact zone with mortars on its roofs, as the reviewer won by hand.
    let budget = [0.4, 0.2, 0.3, 0.4, 0.3, 0.2][style as usize % 6];
    let mut best: Option<(usize, Vec<P>)> = None;
    for half in [200.0f32, 160.0, 140.0, 120.0, 100.0, 80.0, 65.0, 50.0, 40.0] {
        for &q in &spots {
            let sq = vec![p(q.x - half, q.y - half), p(q.x + half, q.y - half), p(q.x + half, q.y + half), p(q.x - half, q.y + half)];
            if sq.iter().any(|v| v.x < 0.0 || v.y < 0.0 || v.x >= g.map.w || v.y >= g.map.h || !g.play[g.cell(*v)]) {
                continue;
            }
            let (cost, land, _) = g.quote_wall(&sq, true);
            if cost as f32 > cash0 as f32 * budget || g.coverage() + land / g.walkable_land > g.max_coverage() {
                continue;
            }
            let n = count(&g, &sq);
            // A compact zone only needs comfortably more than the 4% that wins.
            let n = if style == 1 || style == 5 { n.min(g.initial_civs / 9) } else { n };
            // The reviewer's zone holds the police station: its officers cost nothing.
            let police = style == 5 && g.specials.iter().any(|s| s.ability == crate::map::Ability::Police && g.map.buildings[s.building].poly.iter().all(|&v| crate::map::point_in(&sq, v)));
            let n = n + if police { 1_000_000 } else { 0 };
            if best.as_ref().is_none_or(|b| n > b.0) {
                best = Some((n, sq));
            }
        }
    }
    let (inside, sq) = best.expect("no zone");
    let inside = inside % 1_000_000;
    g.add_wall(sq.clone(), true).unwrap();
    if style == 4 {
        let mid1 = p((sq[0].x + sq[2].x) * 0.5, (sq[0].y + sq[2].y) * 0.5);
        let mut second: Option<(usize, Vec<P>)> = None;
        for &q in spots.iter().filter(|q| q.dist(mid1) > 250.0) {
            let h = 60.0;
            let s2 = vec![p(q.x - h, q.y - h), p(q.x + h, q.y - h), p(q.x + h, q.y + h), p(q.x - h, q.y + h)];
            if s2.iter().any(|v| v.x < 0.0 || v.y < 0.0 || v.x >= g.map.w || v.y >= g.map.h || !g.play[g.cell(*v)]) { continue; }
            let n = count(&g, &s2);
            if second.as_ref().is_none_or(|b| n > b.0) { second = Some((n, s2)); }
        }
        if let Some((_, s2)) = second {
            if g.add_wall(s2.clone(), true).is_ok() {
                for k in 0..400 {
                    let (a, b) = (s2[k / 100], s2[(k / 100 + 1) % 4]);
                    let t = (k % 100) as f32 / 100.0;
                    if g.add_gate(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)).is_ok() { let at = g.gates.last().unwrap().at; let _ = g.upgrade(at); break; }
                }
                let _ = g.upgrade(s2[0]);
            }
        }
    }
    let gates = if style == 3 { 1 } else { 2 };
    for k in 0..400 {
        if g.gates.len() >= gates { break; }
        let t = (k % 100) as f32 / 100.0;
        let side = k / 100;
        let (a, b) = (sq[side % 4], sq[(side + 1) % 4]);
        let at = p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        if g.gates.iter().all(|x| x.at.dist(at) > 60.0) {
            let _ = g.add_gate(at);
        }
    }
    let mid = p((sq[0].x + sq[2].x) * 0.5, (sq[0].y + sq[2].y) * 0.5);
    let half = (sq[1].x - sq[0].x) * 0.5;
    let gate_at: Vec<P> = g.gates.iter().map(|x| x.at).collect();
    // Gates are what the horde chews first, then the wall: one level each before any gun.
    for &gt in &gate_at { let _ = g.upgrade(gt); }
    let _ = g.upgrade(sq[0]);
    let mut roofs: Vec<P> = g.map.buildings.iter().map(|b| b.center).filter(|&q| crate::map::point_in(&sq, q)).collect();
    // Outermost first: they see the walls.
    roofs.sort_by(|a, b| ((b.x - mid.x).abs().max((b.y - mid.y).abs())).total_cmp(&(a.x - mid.x).abs().max((a.y - mid.y).abs())));
    if style == 5 {
        for &q in roofs.iter().rev() {
            if g.units.iter().filter(|u| u.kind == Kind::Mortar).count() >= env("MORTARS", 8.0) as usize { break; }
            let _ = g.place(Kind::Mortar, q);
        }
        for i in 0..g.units.len() { let at = g.units[i].pos; while g.upgrade(at).is_ok() {} }
    }
    if style != 2 {
        for &gt in &gate_at {
            let mut near = roofs.clone();
            near.sort_by(|a, b| a.dist(gt).total_cmp(&b.dist(gt)));
            for q in near.into_iter().take(12) {
                if g.units.iter().filter(|u| u.pos.dist(gt) < 60.0).count() >= 3 { break; }
                let _ = g.place(Kind::Turret, q);
            }
        }
    }
    let kind = if style == 2 { Kind::Turret } else { Kind::Garrison };
    for i in (0..roofs.len()).step_by((roofs.len() / 12).max(1)) {
        let _ = g.place(kind, roofs[i]);
    }
    for &gt in &gate_at { while g.upgrade(gt).is_ok() {} }
    while g.upgrade(sq[0]).is_ok() {}
    for q in roofs {
        let _ = g.place(Kind::Garrison, q);
    }
    for i in 0..g.units.len() { let at = g.units[i].pos; while g.upgrade(at).is_ok() {} }
    if let Some(n) = std::env::var("SP").ok().and_then(|v| v.parse().ok()) { g.sp = n; }
    let sp = g.sp;
    // CARDS=air is a player with no wins yet (no helicopter); CARDS=none never opens the loadout.
    let cards = std::env::var("CARDS").unwrap_or_default();
    if cards != "none" {
        let _ = g.buy(Card::Airstrike);
    }
    if cards.is_empty() {
        let _ = g.buy(Card::Vehicle(VKind::Helicopter));
    }
    g.start();
    if verbose {
        println!("  people {} cash {cash0} left {} sp {sp} zone half {half} inside {inside} units {} mortars {} police {} hordes {} zombies {} land {:.0} specials {:?}", g.initial_civs, g.cash, g.units.len(), g.units.iter().filter(|u| u.kind == Kind::Mortar).count(), g.specials.iter().filter(|s| s.active && s.ability == crate::map::Ability::Police).count(), g.outbreaks.len(), g.zombies.len(), g.walkable_land, g.specials.iter().map(|s| s.ability).collect::<Vec<_>>());
    }
    let mut breach = 0.0;
    while g.phase == Phase::Battle && g.time < 600.0 {
        // Airstrike on the thickest part of the horde that is near the wall.
        if g.tick % 40 == 0 && g.uses_left(Card::Airstrike) > 0 && g.time > 8.0 {
            let near: Vec<P> = g.zombies.iter().map(|z| z.pos).filter(|z| z.dist(mid) > half + 60.0 && z.dist(mid) < half * 1.5 + 200.0).step_by(5).collect();
            let top = near.iter().map(|&a| (g.zombies.iter().filter(|z| z.pos.dist(a) < 70.0).count(), a)).max_by_key(|x| x.0);
            if let Some((k, at)) = top {
                if k > 150 {
                    let _ = g.use_card(Card::Airstrike, at, at);
                }
            }
        }
        if g.time > 2.0 && g.uses_left(Card::Vehicle(VKind::Helicopter)) > 0 {
            let _ = g.use_card(Card::Vehicle(VKind::Helicopter), mid, mid);
        }
        g.step();
        g.fx.clear();
        if breach == 0.0 && g.zones.iter().any(|z| z.breached) {
            breach = g.time;
        }
    }
    (g.phase != Phase::Lost, g.saved_percent(), breach)
}

#[test]
#[ignore]
fn stage1() {
    let n: u64 = std::env::var("SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    let maps = std::env::var("MAPS").unwrap_or("helsinki kotka paris".into());
    for map in maps.split(' ') {
        for style in std::env::var("FIRST").ok().and_then(|v| v.parse().ok()).unwrap_or(0u32)..std::env::var("STYLES").ok().and_then(|v| v.parse().ok()).unwrap_or(4u32) {
            let mut wins = 0;
            let mut row = String::new();
            for seed in 1..=n {
                let (won, saved, breach) = play(map, seed, style, seed == 1 && (style == 0 || style == 5));
                wins += won as u32;
                row += &format!(" {saved:.0}/{breach:.0}");
                eprintln!("{map} st{style} seed{seed} won={won} saved={saved:.1} breach={breach:.0}");
            }
            println!("{map} style {style}: wins {wins}/{n}  saved%/breach s:{row}");
        }
    }
}
