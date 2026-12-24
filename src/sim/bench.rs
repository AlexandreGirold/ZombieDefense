use super::*;

/// `cargo test --release bench -- --ignored --nocapture`
#[test]
#[ignore]
fn step_time() {
    for (name, text) in [("helsinki", include_str!("../../maps/helsinki.map")), ("kotka", include_str!("../../maps/kotka.map"))] {
        for extra in [0usize, 5000, 20000] {
            let t = std::time::Instant::now();
            let mut g = Game::new(Map::parse(text).unwrap(), 6000, 7);
            let load = t.elapsed();
            g.start();
            for i in 0..extra {
                let q = g.civs[(i * 7) % g.civs.len()].pos;
                g.spawn_zombie(p(q.x + 60.0, q.y + 60.0));
            }
            g.zombies.retain(|z| g.terrain[((z.pos.y / CELL) as usize).min(g.gh - 1) * g.gw + ((z.pos.x / CELL) as usize).min(g.gw - 1)] == Terrain::Ground);
            let (mut total, mut worst, mut steps, mut peak) = (0.0, 0.0f64, 0, 0);
            while steps < 2400 && g.phase == Phase::Battle {
                let t = std::time::Instant::now();
                g.step();
                g.fx.clear();
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                total += ms;
                worst = worst.max(ms);
                steps += 1;
                peak = peak.max(g.zombies.len());
            }
            println!("{name} +{extra}: load {load:?}, avg {:.2} ms, worst {worst:.1} ms, peak zombies {peak}, end t={:.0}s civs {} {:?}", total / steps as f64, g.time, g.civs.len(), g.phase);
        }
    }
}
