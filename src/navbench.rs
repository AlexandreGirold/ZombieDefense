//! Movement benchmarks and clips. Not part of the game.
//! `ZMAP=paris.map cargo test --release bench_ -- --ignored --nocapture --test-threads=1`
//! `CLIP=dir` makes `bench_clip` write PPM frames there.

use super::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::time::Instant;

fn load() -> Map {
    let path = std::env::var("ZMAP").unwrap_or_else(|_| "maps/helsinki.map".into());
    Map::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A battle with `zombies` scattered over the streets.
fn battle(zombies: usize, civs: usize) -> Game {
    let mut g = Game::new(load(), civs, 7);
    g.start();
    // Never "lost": the clock must keep running while we time it.
    g.initial_civs = 1;
    // Spread over the same connected streets the civilians live on.
    let spots: Vec<P> = g.civs.iter().map(|c| c.pos).collect();
    while g.zombies.len() < zombies {
        let c = spots[(g.rng.f() * spots.len() as f32) as usize % spots.len()];
        let q = p(c.x + g.rng.range(-60.0, 60.0), c.y + g.rng.range(-60.0, 60.0));
        if g.walkable(g.cell(q)) {
            g.spawn_zombie(q);
        }
    }
    g
}

fn ms(f: impl FnOnce()) -> f64 {
    let t = Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1000.0
}

/// How much neighbours move the same way: 1 = a marching column, 0 = every direction.
fn alignment(before: &[P], after: &[P]) -> f32 {
    let mut cells: HashMap<(i32, i32), (f32, f32, u32)> = HashMap::new();
    for (a, b) in before.iter().zip(after) {
        let d = a.dist(*b);
        if d > 0.2 {
            let e = cells.entry(((a.x / 30.0) as i32, (a.y / 30.0) as i32)).or_default();
            e.0 += (b.x - a.x) / d;
            e.1 += (b.y - a.y) / d;
            e.2 += 1;
        }
    }
    let (mut sum, mut n) = (0.0, 0);
    for (x, y, k) in cells.into_values().filter(|c| c.2 >= 5) {
        sum += (x * x + y * y).sqrt();
        n += k;
    }
    sum / n.max(1) as f32
}

#[test]
#[ignore]
fn bench_game() {
    println!("zombies | step avg ms | step p99 ms | move_zombies | move_civs | sweep slice max | index people | alignment z / c | civs lost in 20 s");
    for n in [1_000, 5_000, 10_000, 20_000, 40_000] {
        let mut g = battle(n, 20_000);
        for _ in 0..20 {
            g.step();
        }
        // Parts, timed on their own.
        let sweep = (0..16).map(|_| ms(|| { g.tick += 1; g.sweep_fields() })).fold(0.0, f64::max);
        g.index_zombies();
        let people = ms(|| g.index_people());
        let mut h = g.clone();
        let mz = (0..20).map(|_| {
            h.tick += 1;
            ms(|| h.move_zombies())
        }).sum::<f64>() / 20.0;
        let mut h = g.clone();
        let mc = (0..20).map(|_| {
            h.tick += 1;
            ms(|| h.move_civs())
        }).sum::<f64>() / 20.0;
        let start = g.civs.len();
        let (mut steps, mut za, mut ca, mut samples) = (Vec::new(), 0.0, 0.0, 0);
        for i in 0..400 {
            if i % 40 == 0 {
                // Alignment over a single step, matching survivors of that step by index.
                let z0: Vec<P> = g.zombies.iter().map(|z| z.pos).collect();
                let c0: Vec<P> = g.civs.iter().map(|c| c.pos).collect();
                let mut h = g.clone();
                h.move_civs();
                h.move_zombies();
                za += alignment(&z0, &h.zombies.iter().map(|z| z.pos).collect::<Vec<_>>());
                ca += alignment(&c0, &h.civs.iter().map(|c| c.pos).collect::<Vec<_>>());
                samples += 1;
            }
            steps.push(ms(|| g.step()));
            g.fx.clear();
        }
        let avg = steps.iter().sum::<f64>() / steps.len() as f64;
        steps.sort_by(f64::total_cmp);
        println!(
            "{n} | {avg:.2} | {:.2} | {mz:.2} | {mc:.2} | {sweep:.1} | {people:.2} | {:.2} / {:.2} | {}",
            steps[steps.len() * 99 / 100],
            za / samples as f32,
            ca / samples as f32,
            start - g.civs.len()
        );
    }
}

/// Grid A* for one walker; returns the path goal-to-start, or None within `cap` expansions.
fn astar(g: &Game, from: usize, to: usize, cap: usize, seen: &mut HashMap<usize, (u32, usize)>) -> Option<Vec<usize>> {
    let w = g.gw;
    let h = |c: usize| ((c % w).abs_diff(to % w).max((c / w).abs_diff(to / w)) as u32) * 10;
    seen.clear();
    let mut open = BinaryHeap::from([Reverse((h(from), from))]);
    seen.insert(from, (0, from));
    let mut n = 0;
    while let Some(Reverse((_, c))) = open.pop() {
        if c == to {
            let mut path = vec![c];
            while *path.last().unwrap() != from {
                path.push(seen[path.last().unwrap()].1);
            }
            return Some(path);
        }
        n += 1;
        if n > cap {
            break;
        }
        let cost = seen[&c].0 + 10;
        g.neighbors(c, |_, b| g.walkable(b), |m| {
            if seen.get(&m).map_or(true, |e| cost < e.0) {
                seen.insert(m, (cost, c));
                open.push(Reverse((cost + h(m), m)));
            }
        });
    }
    None
}

/// The two alternatives: every zombie runs A*, or one leader per 30 m horde does and the rest follow.
#[test]
#[ignore]
fn bench_alternatives() {
    println!("zombies | A* ms each | all A*, 1 repath/s: ms per 50 ms step | hordes (lone) | leader A* ms per step | followers blocked by a building");
    for (n, civs) in [1_000, 5_000, 20_000, 40_000].into_iter().flat_map(|n| [(n, 20_000), (n, 300)]) {
        let mut g = battle(n, civs);
        g.index_zombies();
        // Target: the nearest civilian as the crow flies.
        let mut buckets: HashMap<(i32, i32), Vec<P>> = HashMap::new();
        let key = |q: P| ((q.x / 60.0) as i32, (q.y / 60.0) as i32);
        for c in &g.civs {
            buckets.entry(key(c.pos)).or_default().push(c.pos);
        }
        let target = |q: P| {
            (1..40).find_map(|r| {
                let (x, y) = key(q);
                (-r..=r)
                    .flat_map(|i| (-r..=r).map(move |j| (x + i, y + j)))
                    .filter_map(|k| buckets.get(&k))
                    .flatten()
                    .copied()
                    .min_by(|a, b| a.dist(q).total_cmp(&b.dist(q)))
            })
        };
        let mut hordes: HashMap<(i32, i32), Vec<P>> = HashMap::new();
        for z in &g.zombies {
            hordes.entry(((z.pos.x / 30.0) as i32, (z.pos.y / 30.0) as i32)).or_default().push(z.pos);
        }
        let mut seen = HashMap::new();
        let sample = 300;
        // Zombies far from everyone, which is where the search gets long.
        if civs < 1000 {
            let far = g.map.w * 0.5;
            g.zombies.iter_mut().for_each(|z| z.pos.x = if z.pos.x < far { z.pos.x } else { z.pos.x - far * 0.5 });
            g.zombies.retain(|z| z.pos.x >= 0.0);
        }
        let each = ms(|| {
            for i in 0..sample {
                let q = g.zombies[i * g.zombies.len() / sample].pos;
                if let Some(t) = target(q) {
                    std::hint::black_box(astar(&g, g.cell(q), g.cell(t), 200_000, &mut seen));
                }
            }
        }) / sample as f64;
        let lone = hordes.values().filter(|v| v.len() < 3).count();
        let (mut blocked, mut followers) = (0, 0);
        for v in hordes.values().filter(|v| v.len() >= 3) {
            for &q in &v[1..] {
                followers += 1;
                let d = q.dist(v[0]);
                let k = (d / 3.0).ceil().max(1.0);
                if (1..=k as usize).any(|i| !g.walkable(g.cell(p(q.x + (v[0].x - q.x) * i as f32 / k, q.y + (v[0].y - q.y) * i as f32 / k)))) {
                    blocked += 1;
                }
            }
        }
        println!(
            "{n} z, {civs} civs | {each:.3} | {:.0} | {} ({lone}) | {:.1} | {:.0}%",
            each * n as f64 / 20.0,
            hordes.len(),
            each * hordes.len() as f64 / 20.0,
            100.0 * blocked as f32 / followers.max(1) as f32
        );
    }
}

/// Top-down frames of one street fight, 20 per simulated second.
#[test]
#[ignore]
fn bench_clip() {
    let Ok(dir) = std::env::var("CLIP") else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let mut g = Game::new(load(), 20_000, 7);
    g.start();
    // The crowded spot gets a horde coming in from 90 m away.
    let near = |g: &Game, q: P| g.civs.iter().filter(|c| c.pos.dist(q) < 100.0).count();
    let focus = g.civs.iter().step_by(97).map(|c| c.pos).max_by_key(|&q| near(&g, q)).unwrap();
    g.zombies.clear();
    while g.zombies.len() < 600 {
        let q = p(focus.x - 90.0 + g.rng.range(-40.0, 40.0), focus.y + g.rng.range(-60.0, 60.0));
        if g.walkable(g.cell(q)) {
            g.spawn_zombie(q);
        }
    }
    const SIZE: usize = 720;
    const PX: f32 = 3.0;
    let origin = p(focus.x - SIZE as f32 / PX / 2.0, focus.y - SIZE as f32 / PX / 2.0);
    let mut base = vec![0u8; SIZE * SIZE * 3];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let c = g.cell(p(origin.x + x as f32 / PX, origin.y + y as f32 / PX));
            let rgb = match g.terrain[c] {
                Terrain::Building => [52, 56, 68],
                Terrain::Water => [20, 50, 90],
                _ => [16, 18, 24],
            };
            base[(y * SIZE + x) * 3..][..3].copy_from_slice(&rgb);
        }
    }
    let mut trail = base.clone();
    let mut old: Vec<P> = Vec::new();
    for frame in 0..240 {
        if frame % 40 == 0 {
            let stuck: Vec<P> = old.iter().zip(&g.zombies).filter(|(a, z)| a.dist(z.pos) < 3.0 && g.prey[g.cell(z.pos)] != UNREACHED).map(|(_, z)| z.pos).collect();
            let worst = stuck.iter().copied().max_by_key(|&q| stuck.iter().filter(|s| s.dist(q) < 8.0).count());
            if let Some(q) = worst {
                let c = g.cell(q);
                println!("frame {frame}: stuck {} of {}, biggest pile {} at field {} civ within 6 m: {}", stuck.len(), old.len(), stuck.iter().filter(|s| s.dist(q) < 8.0).count(), g.prey[c], g.civs.iter().any(|v| v.pos.dist(q) < 6.0));
            }
            old = g.zombies.iter().map(|z| z.pos).collect();
        }
        // Old positions fade, so stills show the movement too.
        for (t, b) in trail.iter_mut().zip(&base) {
            *t = ((*t as u32 * 3 + *b as u32) / 4) as u8;
        }
        let mut dot = |q: P, rgb: [u8; 3]| {
            let (x, y) = (((q.x - origin.x) * PX) as i32, ((q.y - origin.y) * PX) as i32);
            for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)] {
                let (x, y) = (x + dx, y + dy);
                if x >= 0 && y >= 0 && (x as usize) < SIZE && (y as usize) < SIZE {
                    trail[(y as usize * SIZE + x as usize) * 3..][..3].copy_from_slice(&rgb);
                }
            }
        };
        g.civs.iter().for_each(|c| dot(c.pos, [240, 240, 240]));
        g.zombies.iter().for_each(|z| dot(z.pos, [90, 255, 150]));
        let mut out = format!("P6 {SIZE} {SIZE} 255\n").into_bytes();
        out.extend_from_slice(&trail);
        std::fs::write(format!("{dir}/{frame:04}.ppm"), out).unwrap();
        g.step();
        g.fx.clear();
    }
    println!("clip: {} zombies, {} civilians left", g.zombies.len(), g.civs.len());
}

/// The numbers the review asked for, on a map as given by ZMAP.
#[test]
#[ignore]
fn bench_review() {
    for (civ_base, n) in [(2_000, 5_000), (2_000, 20_000), (8_000, 5_000), (8_000, 20_000)] {
        let mut g = battle(n, civ_base);
        // Whole city: walk on to the last stage.
        while let Some(mut next) = g.next_stage() {
            next.initial_civs = 1;
            g = next;
        }
        g.start();
        let spots: Vec<P> = g.civs.iter().map(|c| c.pos).collect();
        while g.zombies.len() < n {
            let c = spots[(g.rng.f() * spots.len() as f32) as usize % spots.len()];
            let q = p(c.x + g.rng.range(-60.0, 60.0), c.y + g.rng.range(-60.0, 60.0));
            g.spawn_zombie(q);
        }
        g.zombies.retain(|z| g.terrain[((z.pos.y / CELL) as usize).min(g.gh - 1) * g.gw + ((z.pos.x / CELL) as usize).min(g.gw - 1)] == Terrain::Ground);
        let crowd = g.civs.clone();
        println!("cells {} civilians {} zombies {}", g.terrain.len(), crowd.len(), g.zombies.len());
        for _ in 0..10 {
            g.step();
        }
        let (mut steps, mut most, mut still, mut panicked) = (Vec::new(), 0, 0, 0);
        for _ in 0..200 {
            let before: Vec<(P, f32)> = g.civs.iter().map(|c| (c.pos, c.panic)).collect();
            let mut h = g.clone();
            h.move_civs();
            for ((q, panic), c) in before.iter().zip(&h.civs) {
                if *panic > 0.0 && *panic <= 4.0 {
                    panicked += 1;
                    still += (q.dist(c.pos) < 0.01) as usize;
                }
            }
            // Keep people alive to run from, or the battle is over in seconds.
            let gone = crowd.len().saturating_sub(g.civs.len());
            g.civs.extend(crowd.iter().take(gone).copied());
            g.phase = Phase::Battle;
            g.zombies.truncate(n);
            steps.push(ms(|| g.step()));
            g.fx.clear();
            let mut count = HashMap::new();
            for z in &g.zombies {
                *count.entry(g.cell(z.pos)).or_insert(0) += 1;
            }
            most = most.max(count.values().copied().max().unwrap_or(0));
        }
        let mut plain = battle(n, civ_base);
        let mut pile = 0;
        for _ in 0..200 {
            plain.step();
            plain.fx.clear();
            let mut count = HashMap::new();
            for z in &plain.zombies {
                *count.entry(plain.cell(z.pos)).or_insert(0) += 1;
            }
            pile = pile.max(count.values().copied().max().unwrap_or(0));
        }
        println!("{n}: (no refill) most in one cell {pile}");
        let avg = |mut f: Box<dyn FnMut()>| (0..20).map(|_| ms(&mut f)).sum::<f64>() / 20.0;
        let mut h = g.clone();
        let civs = avg(Box::new(move || { h.tick += 1; h.move_civs() }));
        let mut h = g.clone();
        let zeds = avg(Box::new(move || { h.tick += 1; h.move_zombies() }));
        let mut h = g.clone();
        let field = avg(Box::new(move || { h.tick += 1; h.sweep_fields() }));
        let mut h = g.clone();
        let bite = avg(Box::new(move || h.bite()));
        println!("{n}: parts ms: civs {civs:.1} zombies {zeds:.1} field {field:.1} bite {bite:.1} people index {:.1}", ms(|| g.index_people()));
        steps.sort_by(f64::total_cmp);
        println!("{n}: most zombies in one cell {most}, step median {:.1} ms, worst {:.1} ms, panicked standing still {:.2}%", steps[100], steps[199], 100.0 * still as f64 / panicked.max(1) as f64);
    }
}

/// Paris stage 3 with nothing built: step times, and a picture of the horde to `SHOT=file.ppm`.
#[test]
#[ignore]
fn bench_late() {
    let file = std::env::var("MAP").unwrap_or_else(|_| "maps/paris.map".into());
    let map = Map::parse(&std::fs::read_to_string(file).unwrap()).unwrap();
    let seed: u64 = std::env::var("SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(7);
    let mut g = Game::new(map, 6000, seed);
    g = g.next_stage().unwrap().next_stage().unwrap();
    let civs = g.civs.len();
    // Defended: safe zones with guns round five crowds, as a player at stage 3 would have.
    if std::env::var("WALLS").is_ok() {
        g.cash = 1_000_000;
        let spots: Vec<P> = g.civs.iter().step_by(civs / 40).map(|c| c.pos).collect();
        for c in spots {
            if g.zone_count() < 5 && g.outbreaks.iter().all(|o| o.dist(c) > 250.0) {
                let _ = g.add_wall(vec![p(c.x - 90.0, c.y - 90.0), p(c.x + 90.0, c.y - 90.0), p(c.x + 90.0, c.y + 90.0), p(c.x - 90.0, c.y + 90.0)], true);
            }
        }
        let roofs: Vec<P> = g.map.buildings.iter().map(|b| b.center).filter(|&q| g.inside[g.cell(q)] > 0).collect();
        let mut guns = 0;
        for q in roofs {
            if guns < 60 && g.place(Kind::Garrison, q).is_ok() {
                guns += 1;
            }
        }
        // A gate in the middle of each side, wherever the ground takes one.
        for z in 0..g.zones.len() {
            let pts = g.zones[z].poly.clone();
            for k in 0..pts.len() {
                let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
                for t in [0.5, 0.3, 0.7] {
                    if g.add_gate(p(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)).is_ok() {
                        break;
                    }
                }
            }
        }
        println!("zones {} guns {guns} gate cells {}", g.zone_count(), g.gate.iter().filter(|&&x| x).count());
    }
    g.start();
    let mut steps = Vec::new();
    let secs: f32 = std::env::var("SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(60.0);
    let shot: f32 = std::env::var("AT").ok().and_then(|v| v.parse().ok()).unwrap_or(35.0);
    let mut peak = 0;
    while g.time < secs && g.phase == Phase::Battle {
        steps.push(ms(|| g.step()));
        g.fx.clear();
        peak = peak.max(g.zombies.len());
        if (g.time - shot).abs() < DT / 2.0 {
            println!("at {shot} s: {} zombies, {} civilians", g.zombies.len(), g.civs.len());
            // The share of street cells the horde occupies: lines use few.
            let cells: std::collections::HashSet<usize> = g.zombies.iter().map(|z| g.cell(z.pos)).collect();
            println!("zombies per occupied cell {:.2}", g.zombies.len() as f32 / cells.len() as f32);
            if let Ok(path) = std::env::var("SHOT") {
                let mut rgb = vec![0u8; g.gw * g.gh * 3];
                for c in 0..g.gw * g.gh {
                    let v = match g.terrain[c] {
                        Terrain::Building => [52, 56, 68],
                        Terrain::Water => [20, 50, 90],
                        _ => [16, 18, 24],
                    };
                    rgb[c * 3..][..3].copy_from_slice(&v);
                }
                for q in g.civs.iter().map(|c| (c.pos, [240, 240, 240])).chain(g.zombies.iter().map(|z| (z.pos, [90, 255, 150]))) {
                    let c = g.cell(q.0);
                    rgb[c * 3..][..3].copy_from_slice(&q.1);
                }
                let mut out = format!("P6 {} {} 255\n", g.gw, g.gh).into_bytes();
                out.extend(rgb);
                std::fs::write(path, out).unwrap();
            }
        }
    }
    let inside = g.civs.iter().filter(|c| g.inside[g.cell(c.pos)] > 0).count();
    println!("end {:.0} s: {} alive, {inside} of them in a zone", g.time, g.civs.len());
    let n = steps.len();
    let avg = steps.iter().sum::<f64>() / n as f64;
    steps.sort_by(f64::total_cmp);
    println!("start {civs} civilians, peak {peak} zombies, {n} steps: avg {avg:.1} ms, p95 {:.1}, worst {:.1}", steps[n * 95 / 100], steps[n - 1]);
}

/// Step time over the first two minutes of a stage-3 battle: `ZMAP=maps/paris.map`.
#[test]
#[ignore]
fn bench_stage3() {
    let mut g = Game::new_stage(load(), 6_000, 7, 3);
    g.start();
    let mut steps = Vec::new();
    while steps.len() < 2400 && g.phase == Phase::Battle {
        steps.push(ms(|| g.step()));
        g.fx.clear();
    }
    let avg = steps.iter().sum::<f64>() / steps.len() as f64;
    steps.sort_by(f64::total_cmp);
    println!("stage 3: {} civs at start, {} steps, avg {avg:.2} ms, p99 {:.2} ms, {} zombies at end", g.initial_civs, steps.len(), steps[steps.len() * 99 / 100], g.zombies.len());
}

/// Every map: step time on stages 1 and 3 and seconds until half is lost undefended, `BASE` people on stage 1.
#[test]
#[ignore]
fn bench_half() {
    for name in ["helsinki", "kotka", "paris", "paris-north"] {
        let read = |ext: &str| std::fs::read_to_string(format!("maps/{name}.{ext}")).unwrap();
        let mut map = Map::parse(&read("map")).unwrap();
        map.add_elev(&read("elev")).unwrap();
        for stage in [1, 3] {
            if stage > map.stages.len() + 1 {
                continue;
            }
            let base = std::env::var("BASE").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| crate::sim::civ_base(&map));
            let (mut half, mut total, mut steps) = (Vec::new(), 0.0, 0);
            let mut start = (0, 0, 0, 0.0);
            for seed in 1..=5 {
                let mut g = Game::new_stage(map.clone(), base, 7, stage);
                g.randomize_outbreaks(seed);
                start = (g.initial_civs, g.cash, g.sp, g.walkable_land / 1e6);
                g.start();
                while g.phase == Phase::Battle && g.saved_percent() > 50.0 && g.time < 600.0 {
                    total += ms(|| g.step());
                    steps += 1;
                    g.fx.clear();
                }
                half.push(g.time.round());
            }
            println!("{name} stage {stage}: {:.2} km2, {} people, ${}, {} SP, avg {:.2} ms, half lost at {half:?} s", start.3, start.0, start.1, start.2, total / steps as f64);
        }
    }
}
